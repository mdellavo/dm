# AGENTS.md

Notes for coding agents (and people) working in this repository. The README covers
what the project is and how to run it. This file covers how to change it without
breaking things.

## Before you finish a change

Run whichever of these apply. They're fast, and none of them needs an API key:

```sh
cargo test --workspace
cargo clippy --workspace --all-targets     # must be clean: no warnings
(cd web && npm run check)                  # svelte-check, --fail-on-warnings
(cd web && npm run build)                  # the server serves web/dist
```

CI (`.github/workflows/ci.yml`) runs the same checks on every pull request and push
to `main`, with clippy at `-D warnings`; run them yourself before pushing. To see a change working, run
`./dev.sh --detach` (needs tmux; `./dev.sh stop` ends it) or, without tmux, the two
commands under "Without tmux" in the README. `cargo run -p dm-cli -- eval` plays real
rounds and costs money: run it only when asked, with a `--cost-limit`.

Commit messages say what changed and why, in plain sentences, and end with the
attribution line the session asks for. Commit only when asked. Pushes go to `origin`
(`git@github.com:mdellavo/dm.git`, over SSH).

- **Docs that track the code:** a new route or event kind goes in
  [docs/api.md](docs/api.md); a new `DM_*` variable goes in the README's
  Configuration table (and `config.rs`'s doc comment).
- **CHANGELOG.md** is kept by hand. For a notable change, add a bullet under
  today's date (`## YYYY-MM-DD`, newest first, adding the heading if it's not
  there): one plain past-tense sentence ("Added...", "Fixed..."), no trailing period.
- **Secrets:** never commit API keys, admin tokens (`dmadm_...`), Google client
  secrets, VAPID keys, `terraform.tfvars` or Terraform state. Local keys belong in
  `.claude/settings.local.json` or your shell; deployed ones in SSM Parameter Store.

## How the pieces fit

- **`dm-engine`** is pure: no IO, no async, no Claude.
  - The world (`GameState`) changes only through `Change`. `GameState::apply` checks
    every change and applies a batch all or nothing.
  - Claude's tools (`RoundTools`) wrap that. The round prompt is built in `game.rs`.
  - Anything Claude can do to the world must go through a checked `Change`.
- **`dm-claude`** talks to the Messages API with raw JSON (`llm.rs`), so it can send
  `pause_turn` content back byte for byte and use newer request fields.
  - `Dm::play` runs one round, and returns its outcome along with game-log entries.
    `Dm::play_live` streams it, reporting each roll and the narration so far.
  - **Streaming** (`stream.rs`) rebuilds a streamed response into the same JSON a
    whole one would be, so `pause_turn`, tools, the log and pricing don't change.
    The narration is read from `end_round`'s unfinished input
    (`dm_engine::tools::narration_so_far`). A stream that breaks off is asked for
    again. Test doubles stream with `stream::as_events`.
  - `LocalTools::finished` stops the loop once the round is ended, unless something in
    the same batch failed.
- **`dm-server`** has three main parts:
  - `api.rs` holds the handlers, and `store.rs` holds all SQL.
  - `play.rs` (`Tables`) decides when rounds run: one at a time per game, through a
    per-game lock. A timer is tied to the round it was set for, and is shorter in
    a fight (`FIGHT_TIMEOUT`). Setting one publishes `round_timer` with `plays_at`,
    which the action box counts down.
  - `hub.rs` numbers events per game in the `events` table and wakes listeners through
    a broadcast channel. Presence lives only in memory.
  - The round being played lives only in memory too: `Hub::set_draft` keeps its
    dice and narration so far, sent as unnumbered `narrating` events at most every
    150 ms (and at once for a new roll). Event streams get it; long polling
    doesn't. It's cleared when the round is done or fails, and the stored
    `round_played` replaces it.
- **`web`** keeps one `LiveGame` per open game (`lib/game.svelte.ts`). It loads the
  game, applies small events in place (actions, chat, presence) and refetches on big
  ones (rounds, joins, requests).
  - The game view reads `last_seq` before the game (`fresh` in `api.rs`), so a
    page may get an event it already has, but never misses one. Events applied in
    place must cope with repeats: actions are told apart by `sent_at`, and a
    `round_started` the view already shows is skipped.
  - A refetch asked for during another runs once that one's done, and a fetch
    whose `last_seq` is behind events already applied fetches again.
  - **The map** is 3D, always (`lib/map/renderer3d.ts`, `MapView3D.svelte`), drawn
    with three.js from a tileset's model kit. There's no 2D map and no choosing:
    where WebGL can't start, `MapGrid.svelte` draws a plain grid instead.
    - **Which tileset:** the server sets each game's from its story
      (`prompts::tileset_for`): a prompt's `tileset`, or the premise's words, as
      `kaykit-kenney` (fantasy), `kenney-scifi` or `present-day`. Games from before
      draw with the nearest (`drawnWith` in `lib/tileset.ts`).
    - Those three are made by `web/scripts/add-model-tilesets.py` from Stone Soup
      (`stone-soup-iso`) and Station, whose sheets they borrow. Those two are
      never drawn as maps themselves: their pictures draw the party cards, the map
      key, and anything without a model.
    - `MapView3D` is imported dynamically in `Game.svelte`, so three.js stays out
      of the main bundle. Keep it that way: nothing else should import three.
    - **Models:** a tileset's `models` names a kit in `web/public/tilesets/models`
      (`fantasy.json`, `modern.json`, `present.json`), read by
      `lib/map/models.ts`. It says which GLB draws each kind of ground (`floor`,
      `wall` along the edges of open ground, `pillar`, `door`, `block`, `over`) and
      each look. Anything it leaves out, or that hasn't loaded yet, is drawn from
      the tileset: floors as flat squares and walls and rock as boxes (its `solid`
      section's 32×32 textures), and trees and things as pictures turned to face
      the camera, leaning back when it's high.
    - The GLBs are KayKit's, Kenney's and Quaternius's (CC0), built by
      `web/scripts/build-models.mjs` (see the folder's README). Quaternius's come
      as FBX, turned into GLB first by `web/scripts/convert-fbx.mjs`;
      `build-models.mjs` takes model names to rebuild only those. The kits are
      written by `web/scripts/build-model-kits.py`: each look lists its models
      best first, and a kit takes the first it allows; a group in the list is
      several to vary among, and each thing picks one by its id. Don't edit the
      kit files by hand. A model's `fit` sizes it to a number of squares across.
    - **Models before pictures:** a kit tries its own era's list, then `EVERY`
      (Quaternius's monsters and weapons, and the nearest model for creatures
      with none of their own, like an orc for a goblin), then the other era's,
      so a car in a fantasy game is still a model. Only looks with no model
      anywhere fall back to the tileset's pictures.
    - Looks like vehicles, buildings and furniture exist for the models. Stone
      Soup and Station draw them with borrowed pictures (`FALLBACKS` in
      `web/scripts/add-look-fallbacks.py`) until they have art.
    - Characters keep only the clips a kit's `rigs` name: idle, walk, hit and
      dead.
    - Ground the kit gives a `colour` is drawn as flat tops (raised into blocks
      by `raise`, so whatever stands there stands on top, `#baseAt`), `water` as
      a rippling surface a little below the ground with earth banks, `glow`
      unlit and flowing (`#molten`), and a `bridge` across its water.
    - **Scatter:** a kind of ground's `scatter` spreads about `density` small
      models a square (grass, flowers, stones, crops, bones, litter), placed by
      the square alone (`noise`), kept off its middle, so they never move.
    - Props are drawn like things standing still: the look's model, instanced,
      or its picture where there's none. Several on a square stand round it.
    - Floors, walls and pillars are instanced, and walls are cut down like blocks.
      Characters and trees get their own copies of their materials, lit at their
      square, so they can flash and fade on their own.
    - Light is the light texture (below), sampled by a few lines added to three's
      shaders (`#shade`): a top at its own square, a side at the square it faces,
      a character or picture at the square it stands on. Models are also shaded a
      little by a hemisphere light (sky and ground) and a sun, coloured by tone.
    - **The finish** (`lib/map/grade.ts`): each frame is drawn into a half-float
      buffer (`EffectComposer`), so light can go past white; then a bloom pass,
      where only what's brighter than white glows (fires, lava, spells, halos,
      your ring, kit materials with emissive colour, like a skeleton's eyes);
      then the tone's grade: highlights rolled off smoothly, saturation (less in
      the dark), contrast, a tint in the shadows and highlights, and a vignette.
      The backdrop is cleared with zero alpha, so the grade leaves it alone.
      Anything meant to glow is drawn with colours above 1 (`HDR` in
      `projectiles.ts`).
    - **Characters** are drawn as a cartoon's (`MeshToonMaterial`, three steps,
      `toonRamp`), with their edges lit (`MAP_RIM` in `#shade`): players in their
      own colour, monsters red, anyone else a soft white. Fliers and floaters
      (`HOVERS`) hover and bob; loot twinkles; your ring breathes. Things that
      give off light (`Light.source`) get a halo that wavers with it.
    - **Bursts** (`lib/map/particles.ts`): sparks where a blow lands (when the hit
      flash starts, so after its shot), green motes for healing, dust for a miss
      and a fall, coins leaping up for money gained, stars for a level, a swirl
      round a spell's caster (`Projectiles.onCast`), and embers, frost or magic
      where a spell lands (`onLand`). Points sized by `#pixelsPerUnit`, glowing
      ones added (and bloomed), dust blended. None with reduced motion.
    - **Area titles:** `set_map` takes a `name`, kept as `GameState.area` (up to
      `MAX_AREA_CHARS`); `MapView3D` sweeps it across the map when it changes,
      and once when the page opens.
    - **Portraits:** the map renders each player's model, head and shoulders, to
      a PNG (`#portrait`), handed out through `onPortrait` into
      `lib/portraits.svelte.ts`, which the party cards and character sheets show
      instead of the tileset's picture. The store holds data URLs only, so
      nothing outside the map imports three.
    - Nobody is lost from view: trees in front of someone fade, walls and rock
      in front of them are cut down to stubs, and everyone is also drawn faintly
      through walls.
    - Characters are drawn in three passes (`#render`): the map, then their
      silhouettes where the map hides them, then them. A background colour clears
      the screen whatever `autoClear` says, so it's taken away for the later ones.
    - Model textures come in as `blob:` URLs, which the CSP allows for images
      and connections.
    - The HTML over the map (badges, floating words) is placed after each frame
      through `onFrame`, which projects map points to the screen.
    - A plain wheel scrolls the page; Ctrl or a trackpad pinch zooms.
    - Keys, once the map has focus (a click, or Tab): the arrows move it
      (`Map3D.pan`, a sixteenth of the view a press, kept over the map), Shift
      with ← or → turns it a quarter, and + and − zoom. Nothing else takes keys
      from the map, so typing in the action box is never caught.
    - On-screen arrows (`.pad`, bottom right) move it too: a press is a step,
      and holding keeps it moving. Phones have no keys, and two-finger dragging
      is easy to miss.
    - `cargo test -p dm-engine` checks every kit's files, looks and ground exist.
  - **Light** (`lib/map/lighting.ts`) is a texture, two texels a square, that
    everything is multiplied by. The sky lights open ground by the game's `tone`
    and `weather`; floors, walls, doors and caves are roofed and dark. Each
    character carries a light, and features whose name or look says fire or glow
    (`lightOf`) and `*` squares give off their own, stopped by walls as sight is.
    A light's colour comes from what gives it off (`lightColour`): torches
    orange, candles yellow, magic violet, spirits cyan, poison green, holy things
    gold, machines blue. Its alpha says what the party knows of each square, and the shader draws
    remembered ground as a dim, cold memory.
  - **Weather** (`lib/map/weather.ts`): rain and storms as falling streaks, snow,
    and drifting fog banks over open ground the party knows; embers rising from
    fires, fiery props and lava; fireflies over grass when the sky is dark. An
    outdoor map has a dim sky behind it (`#background`).
  - **Happenings** (`lib/map/happenings.ts`) are what a round did, worked out by
    comparing states: hurt, healed, levelled, a new condition, fell, or gone from
    sight. The map flashes characters for them, plays their hit and fall, and
    `MapView3D` floats the words. Something leaving sight isn't "gone" unless its
    square is still seen. `newArea` tells a new map from more of this one (fog
    changes the rows every move).
  - **Projectiles** (`lib/map/projectiles.ts`): the DM can say what flew in a round
    (`effects` on `end_round`: from, to, kind, missed), up to 8 between things on
    the map; they're stored with the round (`game_rounds.effects_json`), only
    those between things the party can see. When a new round arrives the map
    flies them, one after another once things have moved: arrows, rocks and
    thrown blades arc; shots and spells glow; lasers and lightning flash. A hit
    target's flash, flinch and floating number wait for the shot to land
    (`shotTimes`), and a miss lands beside it.
    A blow in reach is `melee`: nothing flies, the attacker lunges (`Shown.lunge`)
    and it lands about 250 ms later.
  - **Speech:** `end_round` also takes `speech` (id and line, at most 6 of 120
    characters, stored in `game_rounds.speech_json`, only from things the party can
    see). `MapView3D` shows each line in a bubble over the speaker.
  - **Over heads** (`MapView3D`): an HP bar for creatures that are hurt, and a mark
    for each condition. Conditions also tint and fade characters (`conditionLook`
    in the renderer). A hard hit shakes the map; a level gained raises a beam of
    light (`Projectiles.beam`); money gained floats up.
  - **Acting from the map:** picking a square (a click, or a tap) opens a panel over
    the map with things to do there ("Attack the Goblin", "Move 4 squares east to
    the grass"). Like the command palette, picking one sends it at once.
  - **Moving by picking** (`lib/map/path.ts`): once a square is picked, the squares
    your character reaches this round (`REACH`, 6, eight ways, no squeezing past
    corners, others in the way) are tinted in your colour, with a dotted way to the
    square (`Map3D.showRoute`); a mouse previews the way before a click. Ground
    nobody stands on is `BLOCKED`, which must match the engine's `impassable`.
  - `prefers-reduced-motion` turns off flicker, animation, turning, fades,
    projectiles, lunges, shaking and confetti.
  - **Wide screens:** from 960px the game fills the window and never scrolls as a
    page. The map takes everything but a sidebar on the right, whose tabs show the
    story, the party (cards and the map key), the chat and the game, each scrolling on its
    own, with the action box at the foot. `App.svelte` passes the top bar's height
    down as `--bar-height` for this.
  - The map fills whatever box it's given (`MapView3D` has no shape of its own);
    the camera fits and centres the part the party knows (`knownArea`), and ⤢
    goes back to that.
  - **The story** shows the latest three rounds in full. Earlier ones fold to their
    one-line summary until opened. A "Latest" button appears after scrolling back.
  - **No header:** the game's premise, quest and tools (sound, presence,
    notifications, and `GameMenu.svelte` for rarer actions like inviting and
    ending the game) are the **Game** tab, beside Story, Party and Chat (a dock
    tab on phones), so nothing above the map pushes it down. The quest also sits
    over the map's corner, and atop the story on a phone.
  - **Phones:** below 960px, `Game.svelte` shows one view at a time (`view`: story,
    map, chat, party, game), picked in a bar at the bottom. The map fills the screen
    above the action box.
    - Story and chat stay mounted and are hidden with `hidden`, so switching doesn't
      lose a round's dice animation or the chat's place.
    - The action box is sticky within its column: its wrapper is `display: contents`.
    - Phone features (haptics, the screen kept on, share, title counts) live in
      `lib/device.ts`. Each does nothing where it isn't supported.
    - Inputs on touch screens need a font of at least 16px, or iPhones zoom in on
      focus.
    - Check phone layouts at about 400px wide. `./dev.sh` and a narrow Chrome window
      work. Touch-only behaviour (tapping the map) can be checked by dispatching a
      `PointerEvent` with `pointerType: "touch"`.

## The DM's instructions

- **The system prompt** is `crates/dm-engine/src/prompt.md`: how to run a round,
  what each tone means, the map guide, and pacing to an ending.
- **The round prompt** (`game.rs`) gives the premise, the game's `tone`, and for a
  library game its `guide` (`prompts::guide`: length, difficulty, content, the
  opening's setup, the cast, and the `## For the DM` section). Players never get
  the guide: the library's JSON skips those fields (`#[serde(skip)]`).
  - **Caching:** `round_prompt_parts` splits it in two. The game, premise, tone
    and guide come first, the same every round, sent as `stable_context` with its
    own cache mark, so the next round reads them too. A request with tools is
    cached whole from the first (`build_body`), since its continuations resend it.
    Keep anything that changes round to round out of the first part.
  - **`update_state` replies with what changed** (`tools::what_changed`): the
    entities that changed, those gone, a new map's size and name. Never the
    whole world, which Claude already has and would pay for again in every
    request after.
- **A fight's turn order** (`GameState::initiative`, set with `set_initiative`,
  cleared with an empty order): ids, quickest first. Whoever leaves the map leaves
  it, the party is shown only those it can see, and a set order counts as a fight
  (`in_fight`, for the shorter timer). The web app shows it over the map
  (`TurnOrder.svelte`): who has acted, who's still to, the countdown.
- **Round checks** (`dm_engine::checks::check_round`) list what's allowed but
  usually a mistake: a creature with no look, a new map with no name, someone on
  ground nobody stands on, an effect or a line from someone not there, empty
  notes, no quest, a turn order with no enemy in sight. The server records them
  with each round's numbers (`round_stats`); `dm eval` (`dm-cli/src/eval.rs`)
  plays scripted games with the real DM, under a required `--cost-limit`, and
  reports them. Add a check there when a prompt problem turns up.
- **The DM's notebook** (`GameState::notes`, changed with `set_notes`) holds its
  plan between rounds, up to `MAX_NOTES_CHARS`. It's in every round prompt and
  stripped from `party_view`, so players never see it.
- A new library prompt needs `length`, `difficulty`, `content` and a For the DM
  section with its Victory and Defeat; `cargo test -p dm-server` checks.
- **The new-game page** (`routes/NewGame.svelte`) browses the library in a list of
  fixed height that scrolls on its own, searched (titles, blurbs and premises) and
  filtered by genre, beside the chosen story and its premise, so a big library never
  pushes the form down.

## Rules that are easy to break

- **Party chat never reaches Claude.** The round prompt is built only from actions,
  rounds and state. A test plays rounds after chatting and searches every request for
  chat text. Keep it that way.
- **Never set `ANTHROPIC_API_KEY` for development.** Claude Code uses it to sign in,
  so setting it replaces the user's claude.ai login. The app reads
  `DM_ANTHROPIC_API_KEY` first (`dm_claude::api_key()`).
  - If the key is needed in a Claude Code session, it goes in
    `.claude/settings.local.json` (git-ignored) as `DM_ANTHROPIC_API_KEY`.
  - Never print it, `cat` the settings file, or probe for it in other places.
- **Real rounds cost money:** about 5–8¢ each. Use the fake Claude servers in the tests
  for anything automated. Run real rounds only when asked, with a cost limit
  (`--cost-limit` or `DM_COST_LIMIT_USD`).
- **Migrations are append-only.** `MIGRATIONS` in `crates/dm-server/src/db.rs` is
  applied in order by `PRAGMA user_version`. Never edit one that has been committed;
  add a new entry.
- **Natural 20s and 1s:** as such a die lands (`Dice.svelte`), `flashCrit`
  (`lib/crit.svelte.ts`) has `CritFlash.svelte` light the screen: gold rays and
  "Natural 20!", or a grey slump and "Natural 1…". The 1's sound is a sad
  trombone made on the spot (`Sound.trombone`), not a file.
- **Player colours** (`PLAYER_COLOURS`, `playerColour` in `lib/look.ts`) mark a
  player everywhere: their ring and rim light on the map, their card, their name
  in chat and the story's actions (`memberColour`), and their character's name
  in the narration.
- **Names in the narration** (`markNames` in `lib/look.ts`): players' characters
  in their colours, and monsters, people, items (on the map or carried) and
  places by kind (`.name.monster` and so on, coloured in `Story.svelte`). A name
  matches whole or by a word that's its alone, text only, never inside tags.
  Those with a description carry it (`data-tip`), and the story shows it in a
  bubble on hover, focus or tap.
- **The story's look** follows the tileset and tone (`Story.svelte`): fantasy is
  warm with an illuminated first letter each round (none when a round opens on a
  name), sci-fi a terminal, the present day plain print; horror and eerie stories
  are typewritten with red, comedy and whimsy brighter.
- **Item icons** (`ItemIcon.svelte`): a carried item's 3D model, rendered by the
  map like the portraits (`portraits["item:<look>"]`), else its sprite.
  Conditions show the map's mark beside them (`conditionMark`).
- **The journal** (`dm_engine::journal`, `/games/{slug}/journal`, and under the
  spectator and admin views too): everyone and everything the party has seen, built
  from the world logged after each round (`store::logged_worlds`, the game log's
  `state` entries) cut down to `party_view`, so it never holds what the party
  didn't see. `Journal.svelte` is its tab (a sixth item in the phone dock); it's
  fetched when shown and after each round while it is.
- **The ending page** (`routes/Ending.svelte`, at `/g/{slug}/ending`, and at
  `/watch/{token}/ending` for anyone with the spectator link, without signing in):
  the party with portraits (its map makes them), the final map, highlights (the
  beginning, natural 20s and 1s, the fiercest fight, the end), numbers, and the whole
  story. The owner's "Copy a link to share" turns the spectator link on if it's off.
  The story links to it once the game is over.
- **Loot:** a thing someone now carries that they didn't is a `found` happening
  (`happenings.ts`): the map bursts gold over them and `MapView3D` pops its icon
  and name over their head.
- **Look names live in `assets/looks.json`.** The engine (`include_str!`) and the web
  app (a JSON import) both read it. Changing a look means updating every tileset
  manifest, and the model kits (`build-model-kits.py`). `cargo test -p dm-engine`
  checks every tileset draws every look and kind of ground.
- **Descriptions** come from the DM, through changes like everything else.
  - `add` and `give` take an optional `description`, and `describe` takes an `id`
    (anything on the map) or an `item` (something carried).
  - Carried items are plain names, so their descriptions live in
    `GameState.item_descriptions`, keyed by the name in lower case. Ones nobody
    carries are dropped after every batch.
  - In the web app, `Tip.svelte` shows a description on hover, focus or tap. Its
    bubble is fixed to the screen, so lists that clip long names don't clip it.
- **Ground characters** are `TILES` in `dm-engine/src/state.rs` (and `impassable`
  for what nobody stands on). A new one needs:
  - an entry in every manifest: `GROUND_FALLBACKS` in
    `web/scripts/add-look-fallbacks.py` borrows the nearest ground's tiles
  - its look in each model kit (`LANDS` in `build-model-kits.py`): a model floor,
    a `colour`, `water`, `raise` for high ground, `glow`, a `bridge`, `scatter`
  - `TILES` in `web/src/lib/look.ts`, for the CSS fallback and key colours, and
    `tile_style` in `dm-cli/src/display.rs`
  - `INDOORS` in `lighting.ts` if it's under a roof, and `blocks_sight` and
    `BLOCKS` if it blocks sight and light
- **Maps** are up to 50×50 (`MAX_WIDTH`, `MAX_HEIGHT`). Fog keeps each row in a
  `u64`, sent to players as a JSON number, which JavaScript holds exactly only up
  to 2^53, so maps can never be wider than 53 (a compile-time check says so). The
  web app reads the bits with arithmetic (`bit` in `lib/fog.ts`), never with `>>`
  or `&`, which work on 32 bits.
- **Props** (`GameState.props`) are scenery: a look on a square, with no name or
  story, up to `MAX_PROPS` (120). `place`, `clear_props` and `stamp` (a set piece
  from `dm-engine/src/sets.rs`) change them; a new map clears them. Claude gets
  them summed up in a line (`props_summary`), not in the world's JSON. The party
  sees those on ground it has explored.
- **Exact versions in `web/package.json`.** Vite 8 needs Node 20.19+ or 22.12+.
  TypeScript stays on 5.x until svelte-check's TypeScript 7 support is no longer
  experimental. Use `class={...}` objects or arrays rather than `class:` directives, and
  `{const x = $derived(...)}` rather than `{@const}`: Svelte now warns on both, and the
  check fails on warnings. Pin new packages to an exact, existing version.
- **Same origin.** The server refuses changes whose `Origin` isn't `DM_PUBLIC_URL`.
  - In the browser, use exactly that host: `127.0.0.1`, not `localhost`.
  - For the Vite dev server, run the backend with
    `DM_PUBLIC_URL=http://localhost:5173` (`./dev.sh` does this).
- **Svelte 5 runes.**
  - A prop named `state` clashes with `$state`, so rename it locally
    (`let { state: world } = $props()`).
  - `{@const}` must sit directly inside `{#each}`/`{#if}`, not inside an element.
  - Components keyed by a route value read it once, with `untrack`.

## Deployment

`deploy/` holds the Terraform for EC2, S3, SES and Route 53, the instance's first-boot
script (`terraform/user_data.sh.tftpl`) and `deploy.sh`.

- **Never apply for the user.** Never run `terraform apply`, `deploy.sh`, or anything
  else that creates, changes or deletes AWS resources unless asked. Those cost money
  and are hard to undo. `terraform fmt`, `terraform validate` and
  `deploy/deploy.sh --build` are safe.
- **Escaping in the first-boot script.** Terraform fills in the template's
  placeholders, so bash's own `${...}` must be written `$${...}`. After changing it,
  render it with `terraform console` and run `bash -n` and `shellcheck` on the result.
- **Tool versions are pinned with checksums** (Caddy, Litestream) in `server.tf`. To
  update one, use a release at least two weeks old and its published checksum.
- **The server is x86_64** (t3a.micro, Ubuntu). `deploy.sh` builds a static musl
  binary in an Alpine Docker container (`build.Dockerfile`), natively on an x86 Mac.
  Terraform refuses Graviton instance types; switching to arm64 would mean
  cross-compiling for `aarch64-unknown-linux-musl` (for example with cargo-zigbuild)
  and the ARM builds and checksums of Caddy and Litestream.
- **The AWS CLI on the server is a snap** (`/snap/bin/aws`). Snaps run through a
  setuid helper, which the hardened `dm` service (`NoNewPrivileges`) can't use.
  Anything needing the CLI runs as root, like `dm-secrets` through `ExecStartPre=+`.
- **AWS SDK crates** (`aws-config`, `aws-sdk-sesv2`) are pinned to exact versions from
  the same release. Mixing releases pulls in two `aws-smithy-*` versions and fails to
  compile.

## Limits, budgets and shutdown

- **Rate limits** live in `crates/dm-server/src/limits.rs`. They're named `Limit`s, checked
  with `state.limiter.check(limit, key)`, and keyed by user ID or by client IP.
  - Use the `ClientIp` extractor for the IP. Never read `X-Forwarded-For` directly:
    only its last entry is trustworthy, and only from a local proxy with
    `DM_TRUST_PROXY` set.
  - Every POST and PATCH also counts against `WRITES_PER_IP`, in `guard_writes`.
- **Spend** is recorded for every attempt at a round (`store::record_spend`, using
  `Played::cost_usd`). `Tables::pause_reason` checks the game's and the owner's budgets
  before each round: a game's own (`games.cost_limit_usd`) or the server's per-game
  one, and the owner's own daily one (`users.daily_cost_usd`) or everyone's. A new way of calling Claude must record its spend too, or the
  budgets won't see it.
- **Pauses:** a paused round keeps its actions, and `Tables` remembers the reason
  (in memory) until a round plays. The game view sends it as `paused`, so a page
  opened after the `paused` event still says why. `retry_paused` checks each
  paused game every minute and plays its round once the reason has passed (a
  day's spend aging out, a rate limit), so a paused opening doesn't wait for
  someone to act.
- **Shutdown** (`main.rs`):
  1. `tables.close()` stops new rounds.
  2. `hub.shut_down()` ends event streams and long polls; anything new that waits on
     the hub must also stop when `hub.closing()` fires, or shutdown hangs.
  3. `wait_idle` lets rounds in progress finish.
- **Embedding:** `--features embed` builds `web/dist` and `prompts/` into the binary
  (`web.rs`), and needs `npm run build` first. Tests and development run without it
  and read from disk. Without `DM_WEB_DIR`, an embed build serves its own copy.
  - Embedded files get an `ETag` (answering `If-None-Match` with a `304`) and a cache
    time from `cache_control`: a year for hashed `/assets/*`, a day for `/audio/*`,
    and `no-cache` for everything else, tilesets included (their list and
    manifests must be current, or a browser misses a new tileset for a day).
  - Anything served from a new top-level folder that changes without changing its
    name must not be cached long.
  - `cargo test -p dm-server --features embed` tests the embedded server against the
    real build.
- **Google sign-in** (`google.rs`) runs entirely on the server: the browser is
  redirected to Google and back. Don't switch to Google's JavaScript button, which
  would need the CSP opened to Google.
  - The flow's state, nonce and PKCE verifier live in a short-lived cookie,
    `__Host-dm_google` over HTTPS. It's checked and cleared on the callback.
  - The callback ends in a redirect: to `next`, which must pass `safe_next`, or to
    `/login?error=...` with a message for players.
  - Tests fake Google's token endpoint (`fake_google` in `tests/api.rs`). Each code
    is the claims the ID token should carry.
- **The command palette** (`CommandPalette.svelte`, `lib/commands.ts`) offers
  ready-made actions above the action box, and all of them behind ⚡ or ⌘K/Ctrl+K.
  - They come from the DM's `suggestions` on the latest round (an optional
    `end_round` field, at most 4, stored in `game_rounds.suggestions_json`), and
    from the state: things near your character, your items, hurt allies.
  - Picking one sends it at once as the player's action (`ActionBox.sendCommand`),
    leaving anything being written in the box, and says "Sent" for a moment. The
    text reaches Claude as a player's action like any other.
- **Fog of war** (`dm-engine/src/fog.rs`): the party sees about `SIGHT` (6) squares
  from each character, along straight lines that walls, rock, trees and doors
  (`blocks_sight`) stop.
  - `GameState.explored` and `visible` hold a bit per square in each row's `u32`.
    `apply` and `add_player` call `look` to update them; `set_map` starts them over;
    the DM's `reveal` op marks ground explored without anyone seeing it.
  - A world saved before fog (no `explored`) is shown whole, and starts with
    everything explored the first time it changes.
  - **Players only ever get `party_view()`**: unexplored ground as darkness, and
    only their own characters, what's in sight, and features and items on ground
    they've explored. That's the game view, the spectator view and the
    `round_played` event. Anything new that sends the world to players must send
    `party_view()` too. Claude, the CLI and the owner's game log see it whole.
  - The web app only draws remembered squares differently (`lib/fog.ts`, and
    the light map's alpha); it never decides what's hidden.
  - The round prompt leaves the fog's bits out of the world's JSON and instead
    lists what's in the party's sight (`game.rs`), so Claude narrates only that.
- **Character sheets** (`dm-engine/src/sheet.rs`) hang off `Entity.sheet`: class,
  level, XP, armour class, ability scores, conditions, talents and equipped items.
  - Every player's character starts with a blank one (level 1). Worlds saved before
    sheets have none, and the DM fills one in. Anything else gets one when the DM
    first gives it a condition, talent or the like.
  - The DM changes them only through `Change`s: `set_sheet` (which also sets
    `max_hp`), `add_condition`/`remove_condition`, `add_talent`/`remove_talent`,
    `equip`/`unequip`. `set_stat` refuses level, XP and AC, which belong on the
    sheet, and `set_sheet` moves any such old stats off the entity.
  - Equipped items are names as carried, and are forgotten once no longer carried.
  - `LEVEL_XP` is in both `sheet.rs` and `web/src/lib/sheet.ts`, and in the prompt's
    words. Change all three together.
  - In the web app, `CharacterSheet.svelte` opens from a party card. On your own
    sheet, items and talents offer actions that are sent at once
    (`ActionBox`'s exported `sendCommand`), like the command palette.
- **Sound** (`lib/sound.svelte.ts`, `Soundscape.svelte`, `SoundButton.svelte`) plays
  through the Web Audio API, so music loops without a gap and fades between tracks.
  - The server sends each game's `tone`: its prompt's, or one guessed from a custom
    premise (`prompts::tone_for`, "adventure" if nothing fits). `MUSIC` in
    `sound.svelte.ts` picks a track for each. A new tone needs a track there.
  - `Soundscape` compares the world before and after each round to pick effects
    (a new area, a monster, your character hurt, healed, levelled up, richer, or
    given something). `Dice` plays the dice as they tumble.
  - Browsers allow sound only after a click or key press, so nothing plays before.
    Choices are kept in `localStorage` (`dm.sound`), per browser.
  - **Battle music** replaces the tone's track while a monster is in the party's
    sight (`sound.fighting`).
  - **Ambience** (`lib/ambience.ts`) mixes loops in `public/audio/ambience` by the
    ground the party can see, the weather and fires in sight, crossfading as it
    changes. It has its own switch and volume.
  - **Map sounds:** the renderer reports each sound through `Map3D.onSound` (a file
    in `sfx` and a square), and `MapView3D` pans it by where the square is on
    screen: shots and hits by kind, blows, misses, footsteps by ground
    (`stepOn`), and doors. Creatures' voices (`lib/voices.ts`, by look) and storm
    thunder play from `Soundscape`.
  - **Read aloud** (off by default) reads each new round with the device's own
    voices (`speechSynthesis`): the narration, then the lines characters said on
    the map (`speech`), unless characters' voices are turned off. Turning it on
    reads the latest round at once, and each round has a 🔊 button to hear it
    again (`lib/voice/read.ts`). iPhones only let a page speak once it has spoken
    in a tap, so the first tap says a silent word.
    - `lib/voice/cast.ts` picks voices by name, since devices say nothing of who a
      voice sounds like: women and men from the names the big platforms use, the
      better ones first, and never the old robotic ones (MacInTalk's Fred and
      Albert, Eloquence's Eddy and Grandpa) unless there's nothing else. The
      narrator suits the game's tone, or is the player's pick; each character
      gets a voice, pitch and speed by look and name, kept by id.
    - `lib/voice/speaker.svelte.ts` speaks a sentence at a time (Chrome's Google
      voices stop a long utterance part way), and the music dips meanwhile.
    - The Kokoro voice model was tried and taken out: on WebGPU, ONNX Runtime
      Web computes it wrongly (garbled, even in Kokoro's own demo), and on the
      CPU it's several times slower than speech.
  - Files in `web/public/audio` are MP3 (every browser plays it) and must be CC0 or
    similarly free, credited in its README. Audio is cached for a day.
- **The admin panel** (`admin.rs`, `routes/Admin.svelte`, at `/admin`) shows
  totals, the last 30 days (UTC), every player (`components/AdminUsers.svelte`,
  from `/api/admin/users`: searched, filtered and sorted in a list that scrolls on
  its own, each opening onto their games from `/api/admin/users/{id}`), and the
  latest games with their cost.
  - Admins are the emails in `DM_ADMINS_FILE`, read on every request, so editing
    the file takes effect at once. `/api/me` says `admin: true` for them.
  - Anyone else gets a 404 from `/api/admin`, as if it didn't exist.
  - **Game and player screens** (`routes/AdminGame.svelte` at `/admin/games/{slug}`,
    `routes/AdminUser.svelte` at `/admin/users/{id}`) show everything: a game's
    party with accounts and characters, rounds and their cost, what's waiting, the
    whole world and the DM's notes; a player's account, sessions, devices and games.
  - **Admin powers**, each confirmed on the page (`ConfirmButton`, never `confirm()`):
    end a game (`POST /api/admin/games/{slug}/end`), take a player out of a game
    with their character and ban them from it (`.../members/{user_id}/remove`; never
    the owner), let them back in (`.../bans/{user_id}/remove`), and turn
    an account off or on (`POST /api/admin/users/{id}/disabled`; never your own).
    A disabled account (`users.disabled_at`) is signed out everywhere and can't sign
    in or use a session.
  - **Watching any game:** `/admin/games/{slug}/watch` shows it as a spectator does,
    without its link, through `/api/admin/games/{slug}/view` (and `/events`,
    `/poll`). Admins watching aren't counted among the party's spectators.
  - **The game log** (`game_log`) keeps every round's prompt (system and round),
    each request to Claude and its response whole (`api`, from `Played::log_entries`),
    each tool call and its result, the cost, and the game's events. Admins read it
    round by round on the game screen (`components/AdminRoundLog.svelte`, from
    `/api/admin/games/{slug}/log?round=N`), rounds that failed or paused included,
    and can download it whole (`/log.ndjson`). A new way of calling Claude should
    log its exchanges the same way.
  - **Bans** (`game_bans`) are per game. `admit` refuses a banned player however
    they come (invite link, email invite, an approved request), asking to join is
    refused, and banning turns down their waiting requests. Their view of the game
    says `banned`.
  - A removed player's event stream ends with a `removed` event (`Audience::Member`
    rechecks membership whenever it wakes), so they stop seeing the party's chat at
    once.
  - Its SQL is in `store.rs` (`totals`, `days`, `recent_games`, `users`,
    `user_games`). Cost comes from
    `spend`, so it counts every attempt at a round.
  - On the server the file is `/etc/dm/admins`, written on first boot from the
    Terraform `admins` variable. Later changes are made on the server itself.
  - **API tokens** (`api_tokens`, only hashes kept, `dmadm_` prefix) let tools call
    the admin API with `Authorization: Bearer`. The `Admin` extractor takes a
    token or a session; nothing else does, so a token can't use the player API.
    Tokens are made and revoked only from a browser session (`AdminSession`), so
    a token can't make more. One stops working when revoked, when its owner leaves
    the admins file, or when their account is turned off. Admins make them in
    `components/AdminTokens.svelte`.
  - **`dm-mcp`** (`crates/dm-mcp`) is an MCP server over stdio, hand-written
    JSON-RPC (initialize, ping, tools/list, tools/call), that calls the admin API
    with `DM_URL` and `DM_ADMIN_TOKEN`. `.mcp.json` starts it for Claude Code. Its
    tools are thin: a new admin power goes in `admin.rs` first, then gets a tool.
    Tools that change things are marked `destructiveHint`, so clients ask first.
    `game_log` leaves the system prompt and request bodies out unless `full`.
  - **Settings** (`settings.rs`): the model, a `quiet_model` (used for rounds that
    aren't the opening or a fight, in `play_round`; none by default), effort,
    spending limits and game
    counts start from `Config`, and admins change them live (`/api/admin/settings`,
    the admin page's Limits, `set_limits`). Changes are kept in the `settings`
    table and override the environment until reset. Read them with
    `tables.settings.get()`, never `config.model` or the like, or a change won't
    take. The server-wide limit is checked in `Tables::pause_reason` against
    `usage.cost_usd()`; the `UsageTracker` itself has no limit in the server.
  - **The audit log** (`admin_audit`): every admin handler that changes something
    calls `audit` with the `Admin` extractor's second part, "page" or the token
    (`token 3 (Claude)`). A new admin power must too.
  - **Status and errors:** `/api/admin/status` reads what's in memory (`Tables::status`,
    `Hub::everyone_here`, `RateLimiter::refusals`). `recent_log.rs` is a `tracing`
    layer, installed in `main.rs`, keeping the last 500 warnings and errors for
    `/api/admin/errors`; tests and anything else without it simply have none.
  - `POST /api/admin/users/{id}/sign-out` ends a player's sessions and leaves the
    account on.
  - **Repairs** (`AdminGameControls.svelte`, and `dm-mcp`'s tools of the same
    names): `play` (`Tables::play_now`, which says why it can't), a game's own
    `budget`, `world` (`Tables::fix_world`: the DM's own checked `Change`s, under
    the game's lock, sent to the party as `world_changed`), and `rewind`
    (`Tables::rewind`: back to `game_rounds.state_before_json`, kept with each
    round since it was added, dropping later rounds and waiting actions, sent as
    `rewound`). A player's own daily `budget` is on their page.
  - **Round numbers** (`round_stats`, written in `play_round` for every attempt):
    model, cost, tokens, requests, time, refused tool calls and the checks'
    issues. `/api/admin/games/{slug}/stats` lists a game's; `/api/admin/outliers`
    the dearest, slowest, failed, refused and troubled rounds across games, with
    totals and the cache's share (`AdminOutliers.svelte`).
  - **Announcements** (`POST /api/admin/announce`) publish `announcement` to one
    game or every active one; `LiveGame.announcement` shows it until put away.
    `world_changed`, `rewound` and `announcement` are in `SPECTATOR_EVENTS`.
- **Spectator links** (`/watch/{token}`) show a game to anyone, signed in or not.
  - The owner turns the link on (always as a new link, which stops the old one) or
    off through `POST /games/{slug}/watch`. Members see it as `watch_url`.
  - The token is kept unhashed in `games.watch_token`, so the party can copy it
    again. It reveals nothing a copy of the database doesn't already hold.
  - Spectators get only `SPECTATOR_EVENTS` (`api.rs`), a list of allowed kinds:
    never chat, join requests, email addresses or the game's slug. A new event
    kind stays hidden from them until it's added there.
  - Their streams are counted (`Hub::watch`, at most `MAX_SPECTATORS` a game) and
    shown to the party as "watching". They aren't players, so they never count
    towards `online`. When the link changes, their stream sends `watch_closed`
    and ends.
  - In the web app, `Game.svelte` takes `watch` instead of `slug`, and
    `LiveGame.watched` holds the view. Member-only parts check `live.game`.
- **Notifications** (`push.rs`, `web/public/sw.js`) are Web Push, done by hand with
  RustCrypto crates.
  - The `web-push` crate needs OpenSSL, which the static musl build can't have.
  - `matches_the_rfc_example` checks the encryption against RFC 8291's worked
    example, byte for byte. Keep it passing.
  - Endpoints come from browsers, so `Push::check` accepts only the push
    services' hosts. That stops the server being used to POST anywhere (SSRF).
    Don't loosen it. Tests use `push_any_endpoint` for a local fake service.
  - They're sent from `Tables::tell_devices` after a round is recorded, in the
    background, to members with `notify` on who aren't online.
  - `sw.js` caches nothing. It's served `no-cache` like the page, so a new version
    reaches browsers on the next load.
- **Content Security Policy** (`lib.rs`): scripts, styles, images and connections only
  from this site, plus inline styles and `data:` images. A frontend change that loads
  anything from elsewhere will be blocked. Check the browser console after UI changes.

## Testing patterns

- **Engine:** plain unit tests next to the code.
- **Claude:** `dm-claude` tests start a small axum server that answers
  `/v1/messages` with canned responses. Point the SDK at it with
  `Config::with_base_url`.
- **Server:** `crates/dm-server/tests/api.rs` starts the real router on a free port,
  with an in-memory database, an `Outbox` mailer (sign-in codes are read from it) and
  a fake Claude.
  - The fake Claude plays every round in a single response.
  - The `Player` helper keeps a session cookie, and `wait_for` long polls until an
    event of a given kind arrives.
  - Run these tests a few times when touching scheduling or events; they involve
    timing.
- **Frontend:** no unit tests yet. Check UI changes in a browser, through the running
  server or `./dev.sh --detach` (then `./dev.sh stop`).
  - Sign-in codes are in the server log (`type this code: NNNNNN`).
  - Avoid **End game**, which opens a `confirm()` dialog.

## Style

- **Rust:** edition 2024, `anyhow` for errors, `ApiError` at the HTTP edge, and
  `tracing` for logs.
  - Doc comments say what something is for, in plain sentences.
  - Keep functions small, and keep SQL in `store.rs`.
- **TypeScript and Svelte:** strict mode with `noUncheckedIndexedAccess`.
  - Components are small, and styles are scoped.
  - Colours come from the CSS variables in `app.css`.
- **User-facing text:** short and plain. Say what happened and what to do next.
  Errors from the server are shown to players as they are, so write them for players.
- **New tilesets:** add a folder with a README crediting the art and naming its
  license. Check every look on a contact sheet by eye before committing. Picking tile
  indices blind gets about one in seven wrong.
  - `stone-soup-iso` is built by `web/scripts/build-stone-soup-iso.py`, which names
    each tile by its file in the downloaded packs. Change a look there and rebuild.
  - `station` is built by `web/scripts/build-station.py`, which borrows Stone Soup's
    sprites for the looks it has no art for, so build Stone Soup first.
  - **Adding a look** to `assets/looks.json` means every tileset must draw it. Add
    its nearest existing look to `FALLBACKS` in `web/scripts/add-look-fallbacks.py`
    (the build scripts run it), give it models in `build-model-kits.py`, and run
    that and `add-model-tilesets.py`. Then give it real art where a tileset has
    some.
  - The model tilesets (`kaykit-kenney`, `kenney-scifi`, `present-day`) are made by
    `add-model-tilesets.py`; never edit their manifests by hand.
