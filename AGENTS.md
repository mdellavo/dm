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

Commit messages say what changed and why, in plain sentences, and end with the
attribution line the session asks for. Commit only when asked. Pushes go to `origin`
(`git@github.com:mdellavo/dm.git`, over SSH).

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
    per-game lock. A timer is tied to the round it was set for.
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
  - The map is `lib/map/renderer.ts`: WebGL2, one atlas texture, instanced quads.
    Effects live in the fragment shader.
  - **Isometric:** a tileset with `"projection": "iso"` (the default,
    `stone-soup-iso`) draws squares as diamonds. `lib/map/projection.ts` says where
    a square lands in the drawing; the renderer, the zoom and the HTML over the map
    all work in its units (squares top-down, diamond widths isometric).
    - Ground is drawn first. Then walls (`block`, or `half` where a full block would
      hide the ground behind it), trees and creatures stand up, drawn back to front
      by `x + y`. Shadows, rings and places without a picture lie on the ground.
    - A tree or wall in front of anything on the map (creatures, items, places,
      even those drawn as a mark on the ground) fades (`seeThrough`), down to
      35%, by how much of it it covers, so nothing is lost behind one.
    - Each quad says which square it's on and how (`MODE`), so the light map
      still works: ground by its own point, things standing by their square, each
      face of a block by the square it faces.
    - Sheets can have their own `tile_width` and `tile_height`; `tile_size` is a
      diamond's width. A `TileRef`'s `scale` draws it bigger, like the trees.
    - Particles move in squares; isometric, each moves on the screen from where it
      started, so rain still falls straight down.
    - Top-down tilesets still work and can be picked per player. Their walls get
      the drawn front face and shade instead (`#depth`).
  - **3D** (`lib/map/renderer3d.ts`, `MapView3D.svelte`): a tileset with a
    `solid` section is drawn in 3D with three.js, by default. Each player can
    switch with the 2D/3D button on the map; the choice is per browser
    (`lib/map/mode.svelte.ts`, `dm.map` in `localStorage`). If 3D can't start
    (no WebGL), that browser is switched to 2D.
    - `MapView3D` is imported dynamically in `Game.svelte`, so three.js stays out
      of the main bundle. Keep it that way: nothing else should import three.
    - Floors are flat squares and walls and rock are boxes, both instanced by
      texture. Trees and things are pictures turned to face the camera, leaning
      back when it's high. `solid` in the manifest names each ground's `top`,
      `side`, `height` and `door` textures (32×32, on the `solid` sheet).
    - Light is the 2D light texture, sampled by a few lines added to three's
      shaders (`#lit`): a top at its own square, a side at the square it faces, a
      picture at the square it stands on. So light, fog and memory match 2D.
    - Nobody is lost from view: trees in front of someone fade, walls and rock
      in front of them are cut down to stubs, and everyone is also drawn faintly
      through walls.
    - The HTML over the map (badges, floating words) is placed after each frame
      through `onFrame`, which projects map points to the screen.
    - A plain wheel scrolls the page; Ctrl or a trackpad pinch zooms, as in 2D.
    - **Models:** a tileset's `models` names a kit in `web/public/tilesets/models`
      (`fantasy.json` for Stone Soup, `modern.json` for Station), read by
      `lib/map/models.ts`. It says which GLB draws each kind of ground (`floor`,
      `wall` along the edges of open ground, `pillar`, `door`, `block`, `over`) and
      each look. Anything it leaves out, or that hasn't loaded yet, is drawn from
      the tileset's pictures as above.
    - The GLBs are KayKit's and Kenney's (CC0), built by
      `web/scripts/build-models.mjs` (see the folder's README). Characters keep
      only the clips a kit's `rigs` name: idle, walk, hit and dead.
    - Floors, walls and pillars are instanced, and walls are cut down like blocks.
      Characters and trees get their own copies of their materials, lit at their
      square, so they can flash and fade on their own.
    - Characters are drawn in three passes (`#render`): the map, then their
      silhouettes where the map hides them, then them. A background colour clears
      the screen whatever `autoClear` says, so it's taken away for the later ones.
    - Model textures come in as `blob:` URLs, which the CSP allows for images
      and connections.
    - `cargo test -p dm-engine` checks every kit's files, looks and ground exist.
  - **Light** (`lib/map/lighting.ts`) is a texture, two texels a square, that
    everything is multiplied by. The sky lights open ground by the game's `tone`
    and `weather`; floors, walls, doors and caves are roofed and dark. Each
    character carries a light, and features whose name or look says fire or glow
    (`lightOf`) and `*` squares give off their own, stopped by walls as sight is.
    Its alpha says what the party knows of each square, and the shader draws
    remembered ground as a dim, cold memory. Pass `unlit` for anything that should
    glow regardless (rings, particles, glows).
  - **Happenings** (`lib/map/happenings.ts`) are what a round did, worked out by
    comparing states: hurt, healed, levelled, a new condition, fell, or gone from
    sight. The renderer flashes, shakes and bursts for them; `MapView` floats the
    words. Something leaving sight isn't "gone" unless its square is still seen.
    `newArea` tells a new map from more of this one (fog changes the rows every
    move).
  - **Particles** (`lib/map/particles.ts`) are the bursts, and the place's own:
    embers, sparkles, fireflies at night, dust in lit rooms, mist, rain, snow and
    fog. They come only from squares in sight, at most 450 at once.
  - **Depth:** walls get a front face above open ground and a lit top edge;
    floors beside walls are shaded; the living bob a pixel.
  - `prefers-reduced-motion` turns off flicker, particles, bobbing, shakes and
    fades.
  - **Zoom** is a view (`lib/map/view.ts`): the zoom, and the point at the top
    left, in drawing units.
    - The renderer draws it through `u_view`, so zoomed pixels stay sharp.
    - The HTML over the map sits in one `.layer`, scaled and moved to match.
    - Anything new laid over the map goes in that layer, or it won't line up when
      zoomed.
    - The map box uses `overflow: clip`, not `hidden`: the zoomed layer overhangs
      it, and a hidden-overflow box can still be scrolled by a drag.
  - HTML is laid over the map for text, and `MapGrid.svelte` is the fallback without
    WebGL2.
  - **Wide screens:** from 960px the game fills the window and never scrolls as a
    page. The map column and the story column scroll on their own, and the action
    box sits at the bottom of the story's column. `App.svelte` passes the top bar's
    height down as `--bar-height` for this.
  - **The story** shows the latest three rounds in full. Earlier ones fold to their
    one-line summary until opened. A "Latest" button appears after scrolling back.
  - **The header** is one line. Rarer actions (inviting, ending the game) live in
    `GameMenu.svelte`.
  - **Phones:** below 960px, `Game.svelte` shows one view at a time (`view`: story,
    map, chat, party), picked in a bar at the bottom.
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
- **Look names live in `assets/looks.json`.** The engine (`include_str!`) and the web
  app (a JSON import) both read it. Changing a look means updating every tileset
  manifest. `cargo test -p dm-engine` checks every tileset draws every look and kind
  of ground.
- **Descriptions** come from the DM, through changes like everything else.
  - `add` and `give` take an optional `description`, and `describe` takes an `id`
    (anything on the map) or an `item` (something carried).
  - Carried items are plain names, so their descriptions live in
    `GameState.item_descriptions`, keyed by the name in lower case. Ones nobody
    carries are dropped after every batch.
  - In the web app, `Tip.svelte` shows a description on hover, focus or tap. Its
    bubble is fixed to the screen, so lists that clip long names don't clip it.
- **Ground characters** are `TILES` in `dm-engine/src/state.rs`. A new one needs:
  - an entry in every manifest
  - `TILES` in `web/src/lib/look.ts`, for the CSS fallback and key colours
  - possibly a shader effect
- **Exact versions in `web/package.json`.** Node here is 20.8, so stay on Vite 6 and
  `@sveltejs/vite-plugin-svelte` 5. Pin new packages to an exact, existing version.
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
  before each round. A new way of calling Claude must record its spend too, or the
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
  - Picking one only fills the action box. Nothing is sent without pressing Act,
    and the text still reaches Claude as a player's action like any other.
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
    sheet, items and talents offer actions that only fill the action box
    (`ActionBox`'s exported `add`), like the command palette.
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
  - Files in `web/public/audio` are MP3 (every browser plays it) and must be CC0 or
    similarly free, credited in its README. Audio is cached for a day.
- **The admin panel** (`admin.rs`, `routes/Admin.svelte`, at `/admin`) shows
  totals, the last 30 days (UTC) and the latest games with their cost.
  - Admins are the emails in `DM_ADMINS_FILE`, read on every request, so editing
    the file takes effect at once. `/api/me` says `admin: true` for them.
  - Anyone else gets a 404 from `/api/admin`, as if it didn't exist.
  - Its SQL is in `store.rs` (`totals`, `days`, `recent_games`). Cost comes from
    `spend`, so it counts every attempt at a round.
  - On the server the file is `/etc/dm/admins`, written on first boot from the
    Terraform `admins` variable. Later changes are made on the server itself.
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
    and run it on the hand-made manifests (the Kenney ones); the build scripts run
    it themselves. Then give the look its real art where a tileset has some.
