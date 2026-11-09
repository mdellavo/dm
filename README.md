# dm

A tabletop role-playing game run by Claude as Dungeon Master, for a party of friends
in the browser. Forked one way from the `!dm` game in matrix-llm-bot.

## Layout

- `crates/dm-engine`: the game, with no IO. Holds the world and the checked changes
  Claude makes to it (`state`), the dice, `update_state`, and `end_round` tools
  (`tools`), the look names (`looks`), and the round prompt (`game`). The DM's system
  prompt is `src/prompt.md`.
- `crates/dm-claude`: plays a round with Claude. Holds the Messages API loop (`llm`),
  cost tracking with an optional limit (`usage`), and rate-limit backoff (`throttle`).
- `crates/dm-cli`: the `dm` binary, for playing a game in the terminal.
- `crates/dm-server`: the backend, `dm-server`. It handles email sign-in, games and
  invites, plays rounds, and pushes events over SSE with a long-polling fallback.
  Data is stored in SQLite.
- `assets/looks.json`: the look names Claude can pick from. The engine and the web
  app both read it.
- `web/public/tilesets/`: the tilesets the map is drawn with: Tiny Town & Dungeon (the
  default), 1-Bit, and Roguelike, all CC0 art by Kenney and Clint Bellanger. Each has
  sprite sheets and a `manifest.json` saying which tile draws each kind of ground and
  each look. `index.json` lists them. A test in `dm-engine` checks that every tileset
  draws everything. A game has a default tileset, and each player can switch to
  another for themselves.
- `prompts/`: the library of starting premises offered when making a game. Each is
  Markdown with `title`, `blurb`, `tone`, `tileset` and `party` frontmatter. To add
  one, drop in a file; a test checks they all load.

- `web/`: the frontend, built with Svelte 5, TypeScript and Vite 6. It covers sign-in,
  your games, new games, the lobby with invite links, and the game screen: map, key,
  party cards, who's here, the story with its action box, and party chat. The map is drawn with WebGL2 by a small
  renderer in `web/src/lib/map/`. Each tile and sprite is one instanced quad from a
  single texture, and shaders draw the water, mountains, glows and darkness. Creatures
  glide when they move. Labels and tooltips are HTML laid over the map. Without
  WebGL2, it falls back to a map drawn with CSS.

## Running the app

Build the frontend once, then run the server, which serves it:

```sh
(cd web && npm install && npm run build)
DM_ANTHROPIC_API_KEY=sk-ant-... DM_COST_LIMIT_USD=5 cargo run -p dm-server
```

Open <http://127.0.0.1:8080>. Use the same host as `DM_PUBLIC_URL`, not `localhost`,
because the server refuses changes sent from any other origin.

To work on the frontend with hot reload, run the server with
`DM_PUBLIC_URL=http://localhost:5173`, run `npm run dev` in `web/`, and open
<http://localhost:5173>. Vite passes `/api` through to the server. `npm run check`
type-checks the frontend.

## The server

```sh
DM_ANTHROPIC_API_KEY=sk-ant-... DM_COST_LIMIT_USD=5 cargo run -p dm-server
```

It listens on `127.0.0.1:8080` and keeps its database in `data/dm.db`. Sign-in emails
are written to the log for now, not sent. Settings come from the environment:

| Variable | Default | |
| --- | --- | --- |
| `DM_LISTEN` | `127.0.0.1:8080` | address to serve on |
| `DM_DATABASE` | `data/dm.db` | SQLite file |
| `DM_PUBLIC_URL` | `http://` + listen address | used for links in emails and the Origin check |
| `DM_MODEL` | `claude-opus-5-5` | the DM's model |
| `DM_COST_LIMIT_USD` | none | pauses every game once spend reaches it |
| `DM_ROUND_TIMEOUT_SECS` | `60` | how long a round waits after the first action |
| `DM_MAX_ACTIVE_GAMES` | `20` | games not yet over, server-wide |
| `DM_MAX_GAMES_PER_USER` | `3` | games not yet over, per owner |
| `DM_WEB_DIR` | `web/dist` | the built frontend |
| `DM_PROMPTS_DIR` | `prompts` | the prompt library |

### API

Everything is under `/api`, takes and returns JSON, and needs the session cookie,
except signing in.

- `POST /auth/login {email}` sends a link and a 6-digit code. `POST /auth/verify`
  takes `{token}` or `{email, code}` and sets the cookie. `POST /auth/logout`.
- `GET /me` and `PATCH /me {display_name}`. A display name is needed before
  making or joining a game.
- `GET /prompts` is the prompt library. `GET /games` lists your games.
  `POST /games {premise, tileset?, prompt_id?}` makes one, in its lobby.
- `GET /games/{slug}` gives members the full game: state, rounds, waiting actions
  and who's online. Anyone else only sees the lobby.
- `POST /games/{slug}/invites {uses?}` returns an invite link.
  `POST /games/{slug}/email-invites {email}` emails an invite to an address.
  `POST /games/{slug}/join {invite?}` joins, either with an invite link's token or,
  without one, if the address you signed in with was invited.
- `POST /games/{slug}/requests` asks to join, for anyone with the link but no invite.
  Any member answers with `POST /games/{slug}/requests/{id} {approve}`, and the first
  answer stands. Someone turned away can ask again after a day.
- `POST /games/{slug}/start` (owner) plays the opening.
  `POST /games/{slug}/actions {text}` sends your action. `POST /games/{slug}/go` plays
  the round now. `POST /games/{slug}/end` (owner) ends the game.
- `POST /games/{slug}/chat {text}` sends party chat, and `GET /games/{slug}/chat?before=id`
  pages back through it. Chat is out of character and is never put in front of the DM.
- `GET /games/{slug}/events` is a server-sent event stream that resumes from
  `Last-Event-ID`. `GET /games/{slug}/poll?after=N` long polls for 25 seconds.
- `GET /games/{slug}/log` (owner) returns the game log as JSON lines.

A round plays once every member who has the game open has acted, or
`DM_ROUND_TIMEOUT_SECS` after the first action.

## Playing in the terminal

```sh
export DM_ANTHROPIC_API_KEY=sk-ant-...
cargo run -p dm-cli -- new "you found a cave in the woods" --players Alice,Bob --cost-limit 1
cargo run -p dm-cli -- resume saves/cave-in-the-woods-x7k2.json
```

The key is read from `DM_ANTHROPIC_API_KEY`, or `ANTHROPIC_API_KEY` if that isn't set.
For development, use the `DM_` name: Claude Code signs itself in with
`ANTHROPIC_API_KEY`, so setting that (in your shell or in Claude Code's `env`
settings) replaces your claude.ai login. To let Claude Code run games, put the key
in `.claude/settings.local.json`, which git ignores:

```json
{ "env": { "DM_ANTHROPIC_API_KEY": "sk-ant-..." } }
```

Type `Alice: I light a torch` for each player's action. The round plays once everyone
has acted, or with `/go`. `/help` lists the other commands. A round costs about 4¢ on
Claude Opus 5.5. `--model` or `DM_MODEL` picks another model.

The game is saved after every action and round. Each prompt, API request and response,
and tool call is appended to `<save>.log.jsonl`.

## Tests

```sh
cargo test --workspace
```

The Claude tests run against a local fake server, so they need no API key.
