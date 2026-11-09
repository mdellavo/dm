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
- `assets/tiles`: the CC0 sprite sheets the web map will draw from (see its README).

Coming next: `dm-server` (axum, SQLite, email login, SSE) and `web/` (the frontend,
with a WebGL map).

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
