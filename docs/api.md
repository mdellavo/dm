# API and events

The routes are defined in `crates/dm-server/src/lib.rs`; this page describes the player-facing ones.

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
| `GET /games/{slug}/journal` | The party's journal: everyone and everything met so far. |
| `POST /games/{slug}/watch {on}` | Owner only. Turns the spectator link on (as a new link) or off. |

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

**Spectators** (no sign-in)

| | |
| --- | --- |
| `GET /watch/{token}` | The game as spectators see it. 404 if the link is off. |
| `GET /watch/{token}/events`, `/poll`, `/journal` | As for members. |

**Admin**

`/api/admin/...` serves the admin page and `dm-mcp`. It needs a session for an address
in `DM_ADMINS_FILE`, or an admin API token sent as `Authorization: Bearer`. See the
routes in `crates/dm-server/src/lib.rs` and the handlers in `admin.rs`.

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
| `member_left`, `round_timer`, `world_changed`, `rewound`, `announcement` | See where each is published in `crates/dm-server/src`. |

Presence (`{"kind": "presence", "payload": {"online": [...]}}`) is sent as it changes.
It isn't numbered or stored. Neither is `narrating` (the dice and narration of the round
being played, sent on event streams only).
