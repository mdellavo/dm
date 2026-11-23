# dm

A tabletop role-playing game for a party of friends, played in the browser, with Claude
as the Dungeon Master.

One player starts a game from a premise and invites the others by link or email. Each
round, everyone says what their character does. Claude then rolls real dice, changes
the world through checked tools, and narrates what happens. The map is drawn with
WebGL. Each player's health, stats and inventory are shown as HTML cards. Players can
also talk out of character in a party chat the DM never sees.

This is a one-way fork of the `!dm` game in
[matrix-llm-bot](https://github.com/mdellavo/matrix-llm-bot). The game engine came
from there, and everything Matrix-specific was replaced by a Rust web server and a
Svelte frontend.

## Contents

- [Status and milestones](#status-and-milestones)
- [Quick start](#quick-start)
- [Running the dev servers](#running-the-dev-servers)
- [How a game works](#how-a-game-works)
- [Layout](#layout)
- [Configuration](#configuration)
- [API](#api)
- [Events](#events)
- [Deploying](#deploying)
- [Running it from Claude](#running-it-from-claude)
- [Playing in the terminal](#playing-in-the-terminal)
- [Development](#development)
- [Costs and limits](#costs-and-limits)
- [Credits](#credits)

## Status and milestones

Milestones 1 to 8 are done, and Google sign-in has been added since (`0579f26`).
Milestones 9 to 14 are planned, roughly in order.

| # | Milestone | Status | What it covers |
| --- | --- | --- | --- |
| 1 | Engine fork | ✅ `8fb984c` | Cargo workspace. `dm-engine` holds the world, checked changes, dice and DM tools. `dm-claude` holds the Messages API loop, cost tracking and the round runner. `dm-cli` plays a game in the terminal. Later fixes: a round stops at `end_round` (`a8391d9`), and the API key is read from `DM_ANTHROPIC_API_KEY` (`5a0d16b`). |
| 2 | Server core | ✅ `9f7362c` | axum and SQLite. Email sign-in, games with a lobby, invite links, the round scheduler, numbered events over SSE with replay, a long-polling fallback, and presence. |
| 3 | Minimal frontend | ✅ `9176960` | Svelte 5. Sign-in, home, new game, lobby, and the game screen with story, action box and party cards. |
| 4 | WebGL map | ✅ `b35a7d3` | A WebGL2 renderer with shader-drawn water, mountains, glows and darkness, movement tweens, HTML labels and tooltips, and tilesets defined by manifest files. |
| 5 | Invites | ✅ `a4e9b31` | Asking to join from a link, approval by any member (the first answer stands), and invites by email. |
| 6 | Party chat and presence | ✅ `e8528e5` | Out-of-character chat, kept from the DM, in tabs with unread counts, plus a "who's here" strip. |
| 7 | Prompt library and tilesets | ✅ `dde4c48` | Eight starting prompts, 1-Bit and Roguelike tilesets, and per-player tileset switching. |
| 8 | Hardening and deployment | ✅ `534fd48`, `331d3ea` | Email through SES; deployment to EC2 with Terraform (SES, S3, Route 53, Litestream backups, `deploy/deploy.sh`); per-IP and per-user rate limits; per-game and per-owner daily Claude budgets; the frontend and prompts built into a single binary; security headers; shutdown that waits for rounds in progress; and the long-polling fallback, checked in a browser. |
| 9 | Operations | Planned | Knowing when it breaks. CI in GitHub Actions: tests, clippy, `svelte-check`, the web build and `terraform validate` on every push. SES bounce and complaint notifications through an SNS topic with an email subscription (`aws_ses_identity_notification_topic`); SES's suppression list already stops mail to those addresses, but nothing tells anyone, AWS reviewers may ask, and rising rates can get sending paused. CloudWatch alarms to the same topic: status-check auto-recovery, CPU credit balance, disk space, and an uptime check on `/health`. An alert as Claude spend nears the server-wide limit. A script that restores the latest Litestream backup somewhere temporary and checks it. |
| 10 | Accounts and privacy | Planned | Deleting your account and exporting your data (email address, actions, chat). Short privacy and terms pages linked from sign-in, which Google's consent screen needs before it can be published. Passkeys alongside email and Google. Seeing and revoking your sessions ("sign out everywhere"). |
| 11 | Cheaper and faster rounds | Planned | A running recap of older rounds in place of the last five in full, so later rounds cost less than today's 7–8¢. A model per game, chosen by the owner, with an estimated cost per round. ~~Streaming narration over the existing event stream~~ (done: dice and narration appear as the DM writes them). A game's spend against its budget shown to the owner, and a paused game saying why and what to do. |
| 12 | Richer play | Planned | Initiative and turns during fights, checked by the engine through `Change`. ~~Fog of war: players see only tiles their characters have seen~~ (done: about 6 squares of sight, blocked by walls, rock, trees and doors; remembered ground is shaded, and what's out of sight is never sent to players). ~~Every roll Claude makes shown as a dice result in the story~~ (done: each die drawn in HTML, tumbling as a round arrives). ~~Full character sheets, with items the DM gives and players use or drop~~ (done: class, level and XP, armour, ability scores, conditions, talents and equipped items, kept by the DM; a player's own sheet offers use, equip, drop and give as actions). |
| 13 | Sharing and replay | Planned | Exporting a finished game's story as a shareable page or Markdown. ~~Read-only spectator links~~ (done: the owner shares a link from the game menu, and anyone with it watches without signing in). Stepping through the rounds to watch the map and party change. Saving your own premises to a personal library, and sharing them. |
| 14 | Polish and reach | Planned | ~~A mobile layout, with zoom and pan on the map~~ (done: see [On a phone](#on-a-phone)). Accessibility: keyboard play, screen-reader text for map changes, contrast, and reduced motion. Playwright smoke tests for sign-in, making a game, acting and chat. The API's TypeScript types generated from the Rust types (`ts-rs`); they're written by hand for now. |

### Decisions made along the way

- **Identity:** email sign-in by link or 6-digit code, or Google, when it's set up.
  There are no passwords. Both reach the same account for an address.
- **Who approves join requests:** any member. The first decision stands.
- **Narration:** streamed as the DM writes it, with each roll's dice tumbling as
  it's made (this replaced showing whole rounds only, in milestone 11). Long
  polling still gets rounds only once they're done.
- **Code sharing:** a one-way fork. Nothing here needs to stay compatible with
  matrix-llm-bot.
- **Push:** SSE that resumes from `Last-Event-ID`, with long polling as the fallback.
  Nothing needs a low-latency path from client to server, so there are no WebSockets.
- **Map rendering:** a small hand-written WebGL2 renderer, not PixiJS. The map is at
  most 24×16 tiles, so a library would mostly add weight.
- **Music and sound effects:** CC0 files in `web/public/audio`, credited in its README.
  Each game plays the track for its premise's tone, guessed from the words of a
  custom premise, and battle music while a monster is in sight. Ambience loops play
  for the ground the party can see and the weather. Effects play for dice (a natural
  20 or 1 too), rounds, new areas, chat, and what happens to your own character; on
  the map, from where they happen, for blows, shots and spells, footsteps, doors,
  creatures appearing and thunder. Each round can be read aloud by the
  device's own voices, a narrator and a voice for each character. All of it can be turned off or down from 🔊 in the game's header. Nothing
  plays until the page is clicked or tapped.
- **Google sign-in runs on the server,** by redirect, not with Google's JavaScript
  button, so the page loads nothing from Google and the Content Security Policy stays
  closed.

### Smaller enhancements

Not tied to a milestone:

- ~~A command palette of actions for the round~~ (done: the DM suggests next moves,
  and the map, your pack and the party fill in the rest).
- Owner controls: removing a player, handing the game to someone else, renaming it.
- Emailing a player when the party is waiting on them, which they can turn off. Needs
  SES production access.
- Pruning the event history of finished games, so the `events` table doesn't grow
  forever.
- Checking that a player's action can't rewrite the DM's rules. Actions only reach
  Claude as player text, so this is a review and tests, not a new design.
- Terraform state in S3 with locking (see `versions.tf`).
- A staging server, like `staging.dm.quuux.org` on a t3a.nano, to try deploys on
  first.

## Quick start

You need Rust 1.97 or later, Node 20.8 or later, and an Anthropic API key. The dev
servers also use `tmux`.

```sh
(cd web && npm install && npm run build)
DM_ANTHROPIC_API_KEY=sk-ant-... DM_COST_LIMIT_USD=5 cargo run -p dm-server
```

Open <http://127.0.0.1:8080>. Use exactly the host in `DM_PUBLIC_URL`, not
`localhost`, because the server refuses changes sent from any other origin.

Locally, sign-in emails are written to the server log, so the link and code are
there. Deployed, they go out through Amazon SES (`DM_MAIL=ses`).

This runs the server the way it would be deployed: it serves the built frontend from
`web/dist`. While working on the code, use the dev servers instead.

## Running the dev servers

During development, two servers run side by side:
- **`dm-server`** on <http://127.0.0.1:8080>: the API, rounds and events.
- **The Vite dev server** on <http://localhost:5173>: serves the frontend, reloads it
  as you edit, and passes `/api` through to `dm-server`.

Open <http://localhost:5173>.

### With `dev.sh` (tmux)

`dev.sh` needs `tmux` (`brew install tmux`) as well as Rust and Node. From the
repository's root:

```sh
export DM_ANTHROPIC_API_KEY=sk-ant-...      # optional: without it, rounds can't be played
./dev.sh                                   # start the session and attach to it
./dev.sh --detach                          # or start it in the background
./dev.sh --no-browser                      # don't open Chrome (combines with --detach)
./dev.sh stop                              # end the session and both servers
```

Once both servers answer, `dev.sh` opens <http://localhost:5173> in Chrome, or in the
default browser if Chrome isn't installed. On the first run, the Rust build can take
a few minutes before that happens.

It opens a tmux session called `dm-dev`:

```
┌──────────────────────┬──────────────────────┐
│ dm-server (cargo)    │ vite (npm run dev)   │
├──────────────────────┴──────────────────────┤
│ a shell in the repository                   │
└─────────────────────────────────────────────┘
```

- **Session:** running `./dev.sh` again while the session is up attaches to it rather
  than starting another, and doesn't open another tab.
- **Frontend packages:** on the first run, it installs them if `web/node_modules`
  is missing.
- **Settings it gives the server:**
  - `DM_PUBLIC_URL=http://localhost:5173`, so the server's same-origin check accepts
    the Vite page and email links point at it
  - `DM_DATABASE=data/dev.db`; delete that file for a fresh start
  - `DM_COST_LIMIT_USD=2`, unless you set it yourself
- **Passed through from your shell if set:** `DM_ANTHROPIC_API_KEY`,
  `DM_ANTHROPIC_BASE_URL`, `DM_MODEL`, `DM_EFFORT`, `DM_ROUND_TIMEOUT_SECS` and `RUST_LOG`.
- **Signing in:** email isn't sent yet, so sign-in links and codes appear in the
  `dm-server` pane. Look for `type this code: NNNNNN`.
- **Getting around tmux:**
  - `Ctrl-b` then an arrow key moves between panes.
  - `Ctrl-b d` detaches and leaves everything running; `./dev.sh` attaches again.
  - `Ctrl-b z` zooms the current pane in and out.
- **Restarting a server:** each pane is an ordinary shell with the command typed in.
  To restart one (for example, after changing Rust code), press `Ctrl-c` in its pane,
  then up and Enter. Vite reloads frontend changes by itself.

### Without tmux

Run each server in its own terminal, from the repository's root:

```sh
# terminal 1: the API
DM_PUBLIC_URL=http://localhost:5173 DM_DATABASE=data/dev.db DM_COST_LIMIT_USD=2 \
  DM_ANTHROPIC_API_KEY=sk-ant-... cargo run -p dm-server

# terminal 2: the frontend
cd web && npm install && npm run dev
```

Then open <http://localhost:5173>.

### Common problems

- **"That request came from another site."** The page's address doesn't match
  `DM_PUBLIC_URL`. Open exactly <http://localhost:5173>, not `127.0.0.1:5173`, or set
  `DM_PUBLIC_URL` to the address you use.
- **"couldn't listen on 127.0.0.1:8080"** Another server is already running. Stop it,
  or end an old session with `./dev.sh stop`.
- **Vite says port 5173 is in use.** Another project's dev server has it. Vite refuses
  to move to another port, because the server's same-origin check and `dev.sh` both
  expect 5173. Stop the other server first.
- **The DM never answers.** Without `DM_ANTHROPIC_API_KEY`, rounds are paused with a
  message saying so. Set the key and restart `dm-server`.
- **Vite won't start** with an error about the Node version. Node 20.8 or later is
  needed, and the frontend's packages are pinned to work on it. Run `npm install` in
  `web/` after pulling.

## How a game works

1. **Sign in.** Enter your email to get a link and a 6-digit code. Either works once,
   for 15 minutes. Or, if the server has it set up, continue with Google. Either way
   signs in to the same account for that address. The first time, you pick a display
   name (Google's sign-in fills in your first name). Sessions last 30 days.
2. **Start a game.** Pick a beginning from the library (`prompts/`) or write your own
   premise. Its story decides how its map looks: fantasy, sci-fi or the present
   day. The game starts in a lobby.
3. **Gather the party** (up to 6 players), in any of three ways:
   - **Invite link:** good for 5 joins over a week.
   - **Email invite:** whoever signs in with that address joins without asking.
   - **Asking to join:** anyone else with the game's address can ask. Any member can
     let them in or turn them away, and the first decision stands. Someone turned away
     can ask again after a day.
4. **Begin.** The owner starts the game, and Claude plays the opening: it draws the
   map, places the party and sets a goal. Players can still join later. A late joiner
   is placed next to the party, and the DM is told they've arrived.
5. **Play rounds.** Each player says what their character does. A round plays as soon
   as everyone who has the game open has acted, or 60 seconds after the first action,
   or when someone presses **Play now**. In each round, Claude:
   - rolls dice with `roll_dice`. Every roll is shown in the story, die by die, with
     what it was for. When a round you were waiting for arrives, its dice tumble and
     land before the narration appears.
   - changes the world with `update_state`. Every change is checked, and a bad batch
     is refused as a whole.
   - describes what it adds, in a sentence: creatures, people, places, items on
     the map, what players carry, and the players' own characters. Point at
     anything to read its description: hover or tap it on the map, its name in the
     map's key, or a character's name or item on their card.
   - ends with `end_round`, which carries the narration and a one-line summary.

   If a round fails or is paused, its actions are kept for another try.
   The story keeps the latest three rounds in full and folds earlier ones to their
   one-line summary. Click one to read it again, or show the whole story. On a
   computer the game fills the window: the map and the story scroll in their own
   columns, with the action box always at the bottom. Inviting players and ending
   the game are in the ⋯ menu.
6. **Talk.** Party chat is out of character and never sent to Claude.
7. **End.** The story ends when Claude says so, after 150 rounds, or when the owner
   ends the game.

Everything about how each round was played is kept in the game log: the prompt, every
request and response, and every tool call. The owner can download it from
`/api/games/{slug}/log`.

### Notifications

**🔔 Notify me** in a game's header gets you a notification on that device whenever
a round is played and you don't have the game open. Tapping it opens the game.
- It's per game and per player. Turning it on asks the browser's permission the
  first time.
- One notification is kept per game: a new round replaces the last.
- Where it works:
  - desktop Chrome, Edge, Firefox and Safari, while the browser is running
  - Android, even with the browser closed
  - iPhone and iPad (iOS 16.4 or later), but only once the game is on the Home
    Screen and opened from there. The button explains this.

It's Web Push (`crates/dm-server/src/push.rs`, `web/public/sw.js`):
- **Each device:** subscribes with its browser's push service.
- **Each notification:** encrypted for that one device (RFC 8291), and signed with
  the server's key (VAPID, RFC 8292).
- **Allowed endpoints:** only Google's, Mozilla's, Apple's and Microsoft's push
  services.

Make the server's key with `dm-server vapid-key` (or
`cargo run -p dm-server -- vapid-key`), and set it as `DM_VAPID_PRIVATE_KEY`.
`./dev.sh` makes one of its own.

### On a phone

Below 960px wide, the game screen shows one view at a time, picked from a bar at the
bottom:
- **Story:** opens at the newest round.
- **Map:** tap a tile to see what's on it.
  - Pinch or double-tap to zoom in, up to 4×, and drag to move around. Double-tap
    again for the whole map. Zoomed in, the map follows your character when they
    move out of view.
  - On a computer: a trackpad pinch, double-click, or the + and − buttons. Scrolling
    moves a zoomed map.
  - Where the browser allows, **Full screen** fills the screen with the map and
    turns it sideways.
- **Chat**
- **Party:** everyone's cards.

The bar counts new rounds and messages. The action box stays docked above the bar on
Story and Map, and the bar steps aside while the keyboard is up. The premise is cut
to two lines until tapped.

Where the phone supports it, the game also:
- **Buzzes** when dice land, longer for a natural 20, and when it's the party's move
  again. Android only: iPhones don't let web pages vibrate.
- **Keeps the screen on** while a game is being played.
- **Shares invite links** through the system share sheet.
- **Counts in the tab title:** new rounds and messages that arrive while you're away
  show in the title, and on the app's icon once installed.
- **Installs:** "Add to Home Screen" opens it full screen, like an app, with its own
  icon (`web/public/manifest.webmanifest`).

## Layout

```
crates/
  dm-engine/    the game, with no IO
    state.rs      the world, and the checked Changes Claude makes to it
    tools.rs      roll_dice, update_state, end_round
    game.rs       Game, Player, Action, Round, and the round prompt
    looks.rs      look names, read from assets/looks.json
    prompt.md     the DM's system prompt
  dm-claude/    playing a round with Claude
    llm.rs        the Messages API loop: tools, pause_turn, caching, fallback
    round.rs      Dm::play, a round from prompt to Outcome, plus game-log entries
    usage.rs      token and cost tracking, and the cost limit
    throttle.rs   backing off when rate limited
  dm-cli/       the `dm` binary: play in the terminal
  dm-mcp/       an MCP server for running an instance from Claude, through the admin API
  dm-server/    the backend
    auth.rs       email sign-in and sessions
    google.rs     signing in with Google (OpenID Connect, run on the server)
    push.rs       notifications: Web Push encryption, VAPID, and sending
    api.rs        game routes
    store.rs      SQL for games, members, actions, rounds, invites, requests, chat
    play.rs       the round scheduler (Tables)
    hub.rs        numbered events, broadcast to listeners, presence
    prompts.rs    the prompt library
    db.rs         SQLite and migrations
    mail.rs       email: to the log, or through SES
    tests/api.rs  end-to-end tests against a fake Claude
web/            the frontend: Svelte 5, TypeScript, Vite 6
  src/lib/        the API client, LiveGame (events and state), router, session,
                  tilesets, and the 3D map (map/renderer3d.ts, map/models.ts)
  src/components/ map, key, party cards, story, action box, chat, invites, and more
  src/routes/     sign-in, home, new game, and the game screen
  public/tilesets/  the tilesets: sheets plus manifest.json each, and models/
assets/looks.json the look names, shared by the engine and the web app
prompts/        the library of starting prompts (Markdown with frontmatter)
```

### Tilesets

The game only ever names looks (from `assets/looks.json`) and kinds of ground (`.`
grass, `,` path, `_` floor, `#` wall, `^` mountain, `T` tree, `~` water, `W` deep
water, `+` door, `c` cave, `*` glow, `s` sand, `S` snow, `m` mud, `l` lava, `f`
farmland, `=` road, `w` wooden floor, `r` rug, `b` bridge, `h` high ground, and
space for darkness), on maps up to 50 by 50. Besides the things it tracks, the DM
can dress a map with props (scenery like barrels, stalls and tables) and set
pieces (`dm-engine/src/sets.rs`), and the map scatters grass, stones, crops and
the like over the ground by itself. Every map is drawn in 3D from one of
three tilesets of models, which the server picks by the game's story: its prompt's
genre, or the premise's words.

| ID | Name | Models |
| --- | --- | --- |
| `kaykit-kenney` | KayKit & Kenney (fantasy) | KayKit's dungeon, heroes, skeletons and buildings, with Kenney's trees, folk, ships, camps, castles and holidays. Fantasy, history, horror and other worlds. |
| `kenney-scifi` | Kenney (sci-fi) | Kenney's space station, people, aliens and robots, with KayKit's Space Base and everything modern besides. |
| `present-day` | KayKit & Kenney (present day) | Kenney's Mini Market rooms, city streets, cars, homes, furniture, food and people, with KayKit's city and restaurant pieces. |

Each borrows the pictures of a 2D tileset for the party cards, the map key, and
anything without a model: `stone-soup-iso` (Screaming Brain Studios' Isometric
Stone Soup and Dungeon Crawl Stone Soup's sprites) for fantasy, and `station`
(Screaming Brain Studios' Top Down Dungeon Pack, Chasersgaming's people and
ansimuz's aliens and machines) for the others. Their manifests map each look and
kind of ground to tiles on their sheets; the models' kits, in
`web/public/tilesets/models`, map them to models. See that folder's README for
how the models and kits are built.

The map is graded by the game's tone: bright and saturated for comedy and
adventure, cooler for mystery, grey with a heavy vignette for horror. Fires,
lava, spells and glowing things bloom, and lights take the colour of what gives
them off (torches orange, magic violet, poison green). Characters are drawn with
cartoon shading and a lit edge in their player's colour (monsters in red), and
the party cards show a portrait of each character rendered from its model.
Sparks fly from blows, dust puffs up from misses, coins leap from money gained and
spells swirl round their casters; a natural 20 lights the screen gold, a 1 gets a
sad trombone, and each new area's name sweeps across the map as the party arrives.
Pick a square to see where your character can go this round and the way there,
then send "Move 4 squares east" in a tap. Fights show their turn order over the
map, things found pop up over whoever found them, the Journal tab keeps everyone
and everything the party has met, and a finished game has an ending page, with the
party, the final map and the highlights, to share by its spectator link.
The story is styled to match, illuminated for fantasy, a terminal for sci-fi and
typewritten for horror, with the names of characters, creatures and things in
colour, their descriptions a hover away, and the party's items drawn from their
models.

`cargo test -p dm-engine` checks that every tileset draws every look and every
kind of ground with tiles that exist on its sheets, and that every kit's models
exist.

### Prompts

Each file in `prompts/` is one beginning. Players see the front matter's library
fields and the premise; the DM also gets everything else, every round, and the
section after `## For the DM`, which players never see.

```markdown
---
title: Gullrock Light
blurb: The keeper of a storm-battered lighthouse has gone silent.
genre: horror
tone: eerie
tileset: kaykit-kenney
party: 2-4
length: short
difficulty: normal
content: teen
time: night
weather: storm
classes: sailor, doctor, priest, lighthouse inspector
cast:
  - Ada Vell, the keeper, a woman: gaunt and kind, and dead for three days
suggestions:
  - Climb to the lamp room
---
A lighthouse keeper has gone silent on a storm-wracked island...

## For the DM

The truth: ... Clues: ... The twist: ...

Victory: ... Defeat: ...
```

The file name is the ID.
- `genre` is one of `GENRES` in `crates/dm-server/src/prompts.rs` (fantasy, horror,
  sci-fi, present day, history, other worlds). The library is listed and filtered
  by it.
- `tone` picks the music and how the DM writes, so it must be one the web app has a
  track for.
- Required: `length` (short, medium, long), `difficulty` (easy, normal, deadly),
  `content` (family, teen, mature), and a `## For the DM` section that says how the
  story can end (Victory and Defeat).
- Optional, for the DM: `level` (1 to 10), `time` (dawn, day, dusk, night),
  `weather`, `setpiece` (a set from `dm-engine/src/sets.rs`), `classes`, `cast`
  and `suggestions` (up to 4), which the DM offers in the opening.
- Optional, for the library: `credit`, `featured: true` (listed first) and
  `new: true` (marked new).

`cargo test -p dm-server` checks that they all load, use known values, and name
tilesets that exist.

## Configuration

The server reads its settings from the environment.

| Variable | Default | |
| --- | --- | --- |
| `DM_ANTHROPIC_API_KEY` | none | Claude API key. Falls back to `ANTHROPIC_API_KEY`. Without one, the server runs but rounds can't be played. |
| `DM_ANTHROPIC_BASE_URL` | Anthropic's | Another Messages API server, such as a test double. Falls back to `ANTHROPIC_BASE_URL`. |
| `DM_LISTEN` | `127.0.0.1:8080` | Address to serve on. |
| `DM_DATABASE` | `data/dm.db` | The SQLite file. |
| `DM_PUBLIC_URL` | `http://` + listen address | Used for links in emails and for the same-origin check. |
| `DM_MODEL` | `claude-opus-5-5` | The DM's model. |
| `DM_ADMINS_FILE` | none | A file of email addresses, one a line (`#` for comments), of people who may open the admin panel at `/admin`. Read on every visit, so edits count at once. Without it, nobody can. |
| `DM_EFFORT` | the model's | How hard the DM thinks: `low`, `medium`, `high`, `xhigh` or `max`. Opus 5.5 defaults to `medium`, Sonnet 5.5 to `high`. Thinking is most of a round's cost. |
| `DM_COST_LIMIT_USD` | none | Pauses every game once estimated spend, server-wide, reaches it. Spend is saved, so the limit holds across restarts. |
| `DM_GAME_COST_LIMIT_USD` | `5` | Pauses a game once its rounds have cost this much. `0` turns it off. |
| `DM_USER_DAILY_COST_USD` | `2` | Pauses a player's games once the games they own have cost this much in the last 24 hours. `0` turns it off. |
| `DM_ROUND_TIMEOUT_SECS` | `60` | How long a round waits after the first action (at most 30 seconds in a fight). Players see it count down. |
| `DM_MAX_ACTIVE_GAMES` | `20` | Games not yet over, across the whole server. |
| `DM_MAX_GAMES_PER_USER` | `3` | Games not yet over, per owner. |

The model, effort, the three spending limits and the two game counts are where the
server starts. Admins can change them while it runs, on the admin page (**Limits**)
or through `dm-mcp`'s `set_limits`; a change is kept in the database and overrides
the environment, across restarts, until it's reset.
| `DM_WEB_DIR` | built in, or `web/dist` | The built frontend. Any path outside `/api` serves it, falling back to `index.html`. A binary built with `--features embed` carries its own copy and needs none. |
| `DM_PROMPTS_DIR` | built in, or `prompts` | The prompt library, likewise. |
| `DM_TRUST_PROXY` | off | Set to `true` behind a proxy on the same machine (Caddy, deployed). The client's address for per-IP limits is then the last one in `X-Forwarded-For`. |
| `DM_MAIL` | `log` | Where email goes: `log` writes it to the log, and `ses` sends it through Amazon SES, using the environment's AWS credentials and `AWS_REGION`. |
| `DM_MAIL_FROM` | none | Who email is from, like `Dungeon Master <noreply@example.com>`. Needed with `DM_MAIL=ses`. |
| `DM_GOOGLE_CLIENT_ID`, `DM_GOOGLE_CLIENT_SECRET` | none | Turn on signing in with Google. Both are needed; see [Signing in with Google](#signing-in-with-google). |
| `DM_VAPID_PRIVATE_KEY` | none | The server's key for notifications, from `dm-server vapid-key`. Without it, there are none. See [Notifications](#notifications). |
| `DM_VAPID_SUBJECT` | the public URL, if https | Who push services can contact about this server: an `https:` URL or a `mailto:`. |

`RUST_LOG` controls log verbosity. The default is `info,tower_http=warn`.

### Signing in with Google

1. In [Google Cloud Console](https://console.cloud.google.com/apis/credentials),
   set up the OAuth consent screen (external, with the `openid`, `email` and
   `profile` scopes), then create an **OAuth client ID** of type **Web
   application**.
2. Add `<DM_PUBLIC_URL>/api/auth/google/callback` as an authorized redirect URI:
   `https://dm.example.com/api/auth/google/callback` deployed, and
   `http://localhost:5173/api/auth/google/callback` for `./dev.sh`. No JavaScript
   origins are needed.
3. Set `DM_GOOGLE_CLIENT_ID` and `DM_GOOGLE_CLIENT_SECRET`. The sign-in page then
   shows **Continue with Google**. Deployed, see
   [deploy/README.md](deploy/README.md#signing-in-with-google).

The whole flow runs on the server: the browser goes to Google and back to the
callback, which exchanges the code for an ID token (with PKCE and the client
secret) and checks its issuer, audience, expiry and nonce. The page loads nothing
from Google, so the Content Security Policy is unchanged. Only verified addresses
sign in, to the account with that address, made if it's new.

## API

Everything is under `/api` and uses JSON. Except for signing in and the prompt list,
every call needs the `dm_session` cookie. Errors look like `{"error": "..."}`. Changes
sent with an `Origin` other than `DM_PUBLIC_URL` are refused.

**Signing in**

| | |
| --- | --- |
| `POST /auth/login {email}` | Sends a link and a code. Answers the same whether or not the address has an account. At most 5 an hour per address. |
| `POST /auth/verify {token}` or `{email, code}` | Sets the session cookie. Five wrong codes use up the sign-in. |
| `POST /auth/logout` | |
| `GET /auth/methods` | `{email, google}`: which ways of signing in are on. |
| `GET /auth/google?next=/path` | Not JSON: the browser goes here, and is sent to Google. Google sends it back to `GET /auth/google/callback`, which sets the session cookie and goes on to `next`, or to `/login?error=...` if it failed. |
| `GET /me`, `PATCH /me {display_name}` | A display name is needed before making or joining a game. |

**Notifications**

| | |
| --- | --- |
| `GET /push/key` | `{public_key}`, the server's key for subscribing. 404 if the server sends no notifications. |
| `POST /push/subscriptions` | A device's subscription, as the browser's `PushSubscription.toJSON()` gives it. Only push services' endpoints are accepted. |
| `POST /push/unsubscribe {endpoint}` | Forgets one of your devices. |
| `POST /games/{slug}/notify {on}` | Notifications for this game, on or off. `me.notify` in the game says which. |

**Games**

| | |
| --- | --- |
| `GET /prompts` | The prompt library. |
| `GET /games` | Your games. |
| `POST /games {premise, tileset?, prompt_id?}` | Makes a game, in its lobby. |
| `GET /games/{slug}` | For a member: everything, including state, rounds, waiting actions, who's online, the round being played, waiting join requests and recent chat. For anyone else: the lobby, plus whether they're invited or waiting. |
| `POST /games/{slug}/start` | Owner only. Plays the opening. |
| `POST /games/{slug}/actions {text}` | Your character's action, up to 500 characters and 3 waiting per player. |
| `POST /games/{slug}/go` | Plays the round now. |
| `POST /games/{slug}/end` | Owner only. |
| `GET /games/{slug}/rounds` | Played rounds. |
| `GET /games/{slug}/log` | Owner only. The game log as JSON lines. |

**Joining**

| | |
| --- | --- |
| `POST /games/{slug}/invites {uses?}` | An invite link: 5 uses by default, at most 20, valid for a week. |
| `POST /games/{slug}/email-invites {email}` | Emails an invite. At most 20 a day per game. |
| `POST /games/{slug}/join {invite?}` | Joins with a link's token, or without one if your address was invited. |
| `POST /games/{slug}/requests` | Asks to join. |
| `POST /games/{slug}/requests/{id} {approve}` | Any member decides. A second decision gets a 409 saying who already decided. |

**Chat and live updates**

| | |
| --- | --- |
| `POST /games/{slug}/chat {text}` | Party chat: up to 1,000 characters, 10 per 15 seconds. Never sent to Claude. |
| `GET /games/{slug}/chat?before=id` | Older chat, 50 messages at a time. |
| `GET /games/{slug}/events` | Server-sent events. Resumes from `Last-Event-ID` or `?after=`. |
| `GET /games/{slug}/poll?after=N` | Long polling. Answers when there's something after `N`, or after 25 seconds. |

`GET /health` answers `{"ok": true}`.

## Events

Each event a game sends is stored with a number that counts up within that game, so a
client that reconnects gets everything it missed. Each event is sent as
`{seq, kind, payload, at}`.

| Kind | Payload |
| --- | --- |
| `game_started` | `party` |
| `member_joined` | `member`, `entity` |
| `join_requested` | `request` |
| `request_decided` | `id`, `name`, `approved`, `by` |
| `action` | `round`, `action` |
| `round_started` | `round` |
| `round_played` | `round` (with narration, summary, rolls and actions), `state`, `game_over`. Each roll is `{reason, dice, sides, faces, modifier, total}`; rounds played before faces were kept have none. |
| `round_failed`, `paused` | `round`, `reason` |
| `game_over` | `reason` |
| `chat` | `message` |

Presence (`{"kind": "presence", "payload": {"online": [...]}}`) is sent as it changes.
It isn't numbered or stored.

## Deploying

`deploy/` holds everything for running the game on AWS: Terraform for an EC2 instance,
S3, SES and the domain, plus `deploy/deploy.sh` to build and ship releases. It costs
about $11.30–11.80 a month before Claude, on a t3a.micro running Ubuntu. See [deploy/README.md](deploy/README.md) for the
steps.

In short:

```sh
cd deploy/terraform && cp terraform.tfvars.example terraform.tfvars   # set your domain
terraform init && terraform apply
aws ssm put-parameter --overwrite --type SecureString \
  --name "$(terraform output -raw api_key_parameter)" --value 'sk-ant-...'
cd ../.. && deploy/deploy.sh
```

For the server's logs, open a shell on it through SSM and use `journalctl -u dm -f`.
[Logs](deploy/README.md#logs) in deploy/README.md has the details.

## Running it from Claude

`dm-mcp` is an MCP server that lets Claude (Claude Code, Claude Desktop, or any MCP
client) run an instance through its admin API: check usage and spend, list and
inspect games and players, read each round's log of prompts and Claude's
responses, and end games, remove or unban players, and turn accounts off or on.

1. On the admin page (`/admin`), under **API tokens**, make a token. It's shown once.
   A token works only for the admin API, and only while you're in the admins file.
2. Give it to Claude Code, for example in `.claude/settings.local.json` (git-ignored):

   ```json
   { "env": { "DM_ADMIN_TOKEN": "dmadm_..." } }
   ```

   `DM_URL` picks the instance (`https://dm.quuux.org` unless set).
3. The repository's `.mcp.json` starts it (`cargo run --release -p dm-mcp`) as the
   `dm-admin` server. Approve it when Claude Code asks, and run
   `cargo build --release -p dm-mcp` once first so it starts quickly.

Its tools:

- **Reading:** `usage`, `server_status` (release, uptime, spend against the limit,
  rounds playing, paused games and why, who's online, rate limits hit),
  `recent_errors` (the latest warnings and errors, kept in memory), `get_limits`,
  `list_games`, `get_game`, `game_log`, `list_players`, `get_player`, `audit_log`,
  `round_stats` (each attempt at a game's rounds: cost, tokens, cache, time,
  refused calls, and what the checks found), `outliers` (the rounds across every
  game that stand out) and `health`.
- **Changing things** (Claude Code asks first): `set_limits` (spending limits, model,
  a cheaper `quiet_model` for rounds that aren't openings or fights, effort and game
  counts, at once and without a restart), `play_round`, `set_game_budget`,
  `fix_world`, `rewind`, `announce`, `set_player_budget`, `end_game`,
  `remove_player`, `unban_player`, `set_account_disabled` and
  `sign_out_everywhere`.

Everything that changes something is kept in the audit log, with how it was done:
from the admin page, or with which token. For another MCP client, run the binary
with the same two environment variables.

### To do

More admin powers for `dm-mcp`. Each goes in `admin.rs` first, then gets a tool, and
the admin page can show it too. Roughly in the order worth building.

- Smaller repairs: edit the DM's notes, reopen a game ended by mistake, hand a
  game to another owner, turn off its spectator link.
- The library's use: which stories are played, how far games get, and where
  they're left.

## Playing in the terminal

```sh
export DM_ANTHROPIC_API_KEY=sk-ant-...
cargo run -p dm-cli -- new "you found a cave in the woods" --players Alice,Bob --cost-limit 1
cargo run -p dm-cli -- resume saves/cave-in-the-woods-x7k2.json
```

- Type `Alice: I light a torch` for each player's action. The round plays once
  everyone has acted, or on `/go`. `/help` lists the other commands.
- The game is saved after every action and round. The full game log is appended to
  `<save>.log.jsonl`.

To check the DM after a prompt change, `dm eval` plays three short scripted games
with the real DM (a goblin raid, a derelict starship, a country-house murder) and
reports, round by round, what the checks find: creatures with no look, a map with
no name, someone standing in a wall, effects from nobody, empty notes. It costs
money (about $0.30 a game), so it needs a cost limit, and fails if any round had
issues:

```sh
cargo run -p dm-cli -- eval --cost-limit 1 --rounds 2
```

## Development

To run the app while working on it, see [Running the dev servers](#running-the-dev-servers).
To check a change:

```sh
cargo test --workspace                     # all Rust tests; no API key needed
cargo clippy --workspace --all-targets     # keep it clean
(cd web && npm run check)                  # type-check the frontend
(cd web && npm run build)                  # build web/dist for the server to serve
```

- **Claude in tests:** tests that touch Claude run against a local fake Messages API.
  The server's end-to-end tests are in `crates/dm-server/tests/api.rs`.
- **The API key and Claude Code:** use `DM_ANTHROPIC_API_KEY`, not
  `ANTHROPIC_API_KEY`. Claude Code signs itself in with `ANTHROPIC_API_KEY`, so
  setting that replaces your claude.ai login. To let Claude Code run real games, put
  the key in `.claude/settings.local.json`, which git ignores:
  ```json
  { "env": { "DM_ANTHROPIC_API_KEY": "sk-ant-..." } }
  ```
- **Node:** the frontend's tools are pinned to exact versions that work on Node 20.8:
  Vite 6, Svelte 5, TypeScript 5.9 and svelte-check 4. Vite 7 and later need Node
  20.19 or later.

See [AGENTS.md](AGENTS.md) for the conventions and pitfalls in this codebase.

## Costs and limits

- **Round cost:** about 5–8¢ on Claude Opus 5.5, rising as the story gets longer.
  Every attempt's cost is recorded, against the game and against its owner, and
  appears in the game log as a `cost` entry.
- **Budgets:** a game pauses, with the reason shown to the party and its actions kept,
  when any of these is reached:
  - its own budget (`DM_GAME_COST_LIMIT_USD`, $5 by default)
  - its owner's spend over the last 24 hours (`DM_USER_DAILY_COST_USD`, $2 by default)
  - the server-wide limit (`DM_COST_LIMIT_USD`)
- **Requests per round:** three, typically. Rolls, then changes, then the ending. A
  round stops as soon as `end_round` succeeds, unless something in the same batch was
  refused, in which case Claude gets to fix it.
- **Limits per IP** (kept in memory, so a restart resets them):
  - 300 changes (POSTs and PATCHes) a minute
  - 20 sign-in emails an hour, across addresses
  - 30 sign-in attempts per 15 minutes, so codes can't be guessed across addresses
- **Limits per player:**
  - 5 sign-in emails an hour per address, and 5 wrong codes per sign-in
  - 3 games going at once, and 10 new games a day
  - 50 invite links, 30 email invites and 20 join requests a day
  - 500-character actions, 3 waiting at a time
  - chat: 10 messages per 15 seconds
  - 8 open event streams per game, across tabs
- **Limits per game:** 6 players, 20 waiting join requests, 20 email invites a day, and
  150 rounds. The server runs at most 20 games at once.
- **Security headers** on every response: a Content Security Policy allowing only
  this site's own scripts, styles, images and connections; no framing; `nosniff`; and
  HSTS when served over HTTPS.
- **Restarts and deploys:** on `SIGTERM`, the server stops starting rounds and ends
  event streams (browsers reconnect and catch up). It then waits up to two minutes for
  any round being played, so no one's actions are lost.

### When event streams don't get through

Some networks' proxies hold server-sent events back. A page whose stream keeps failing
switches to long polling by itself, and shows "Polling" in the header. Adding
`?transport=poll` to a game's address forces polling (and remembers it, in that
browser); `?transport=stream` switches back.

## Credits

All the art is CC0 1.0 (<https://creativecommons.org/publicdomain/zero/1.0/>):

- 3D models by Kenney (<https://kenney.nl>) and KayKit, by Kay Lousberg
  (<https://kaylousberg.com>), from 22 of their packs (listed in
  `web/public/tilesets/models/README.md`)
- Isometric Stone Soup and the Top Down Dungeon Pack by Screaming Brain Studios,
  and Dungeon Crawl Stone Soup's sprites, by its artists
- Modern people by Chasersgaming, and aliens and machines by ansimuz

Each tileset's folder has a README saying exactly which files came from where.
