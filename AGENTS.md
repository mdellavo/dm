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
  - `LocalTools::finished` stops the loop once the round is ended, unless something in
    the same batch failed.
- **`dm-server`** has three main parts:
  - `api.rs` holds the handlers, and `store.rs` holds all SQL.
  - `play.rs` (`Tables`) decides when rounds run: one at a time per game, through a
    per-game lock. A timer is tied to the round it was set for.
  - `hub.rs` numbers events per game in the `events` table and wakes listeners through
    a broadcast channel. Presence lives only in memory.
- **`web`** keeps one `LiveGame` per open game (`lib/game.svelte.ts`). It loads the
  game, applies small events in place (actions, chat, presence) and refetches on big
  ones (rounds, joins, requests).
  - The map is `lib/map/renderer.ts`: WebGL2, one atlas texture, instanced quads.
    Effects live in the fragment shader.
  - HTML is laid over the map for text, and `MapGrid.svelte` is the fallback without
    WebGL2.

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
