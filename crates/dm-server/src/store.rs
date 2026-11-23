//! Games, their members, waiting actions, played rounds, invites, the game log, and
//! the devices players get notifications on.

use anyhow::{Context, Result};
use dm_engine::game::{self, Action, Player, Round};
use dm_engine::state::GameState;
use dm_engine::tools::{Effect, Roll, Speech};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use serde_json::{Value, json};

use crate::db::{Database, now_ms};
use crate::push::{Keys, Subscription};
use crate::secret;

pub const LOBBY: &str = "lobby";
pub const ACTIVE: &str = "active";
pub const OVER: &str = "over";
pub const OWNER: &str = "owner";
pub const PLAYER: &str = "player";

/// The user ID actions are noted under when the game says something itself, like
/// who joined. It's no member's, so it never counts as anyone acting.
pub const SYSTEM: &str = "system";

#[derive(Debug, Clone)]
pub struct GameRow {
    pub id: i64,
    pub slug: String,
    pub premise: String,
    pub owner_id: i64,
    pub status: String,
    pub round: u32,
    pub state: GameState,
    pub updated_at: i64,
    pub tileset: String,
    /// The library prompt it began from, if it did.
    pub prompt_id: Option<String>,
    /// Its own budget, set by an admin over the server's per-game one.
    pub cost_limit_usd: Option<f64>,
}

impl GameRow {
    /// The game as the engine plays it, in `tone`, with the DM's `guide`.
    pub fn engine(&self, tone: String, guide: String) -> game::Game {
        game::Game { name: self.slug.clone(), premise: self.premise.clone(), tone, guide, round: self.round, state: self.state.clone() }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub user_id: i64,
    pub role: String,
    pub name: String,
    pub entity_id: String,
    pub joined_at: i64,
    /// Whether they get a notification on their devices when a round is played.
    pub notify: bool,
}

impl Member {
    pub fn player(&self) -> Player {
        Player { user_id: self.user_id.to_string(), name: self.name.clone(), entity_id: self.entity_id.clone() }
    }
}

/// A played round, as shown to players.
#[derive(Debug, Clone, Serialize)]
pub struct PlayedRound {
    pub round: u32,
    pub actions: Vec<Action>,
    pub narration: String,
    pub summary: String,
    pub rolls: Vec<Roll>,
    /// What the DM suggested the party might do next.
    pub suggestions: Vec<String>,
    /// What flew across the map, between things the party could see.
    pub effects: Vec<Effect>,
    /// What things the party could see said aloud.
    pub speech: Vec<Speech>,
}

const GAME_COLUMNS: &str = "id, slug, premise, owner_id, status, round, state_json, updated_at, tileset, prompt_id, cost_limit_usd";

fn read_game(row: &Row<'_>) -> rusqlite::Result<(GameRow, String)> {
    let state_json: String = row.get(6)?;
    Ok((
        GameRow {
            id: row.get(0)?,
            slug: row.get(1)?,
            premise: row.get(2)?,
            owner_id: row.get(3)?,
            status: row.get(4)?,
            round: row.get(5)?,
            state: GameState::new(&[]),
            updated_at: row.get(7)?,
            tileset: row.get(8)?,
            prompt_id: row.get(9)?,
            cost_limit_usd: row.get(10)?,
        },
        state_json,
    ))
}

fn with_state((mut game, state_json): (GameRow, String)) -> Result<GameRow> {
    game.state = serde_json::from_str(&state_json).with_context(|| format!("game {} has a broken state", game.id))?;
    Ok(game)
}

/// How a new game begins: its premise, how its map is drawn, and the library prompt
/// it came from, if any.
pub struct NewGame<'a> {
    pub premise: &'a str,
    pub tileset: &'a str,
    pub prompt_id: Option<&'a str>,
}

/// A new game in its lobby, with its owner as its first member.
pub fn create(db: &Database, owner_id: i64, owner_name: &str, new: &NewGame<'_>) -> Result<GameRow> {
    let premise = new.premise;
    let now = now_ms();
    let id = db.transaction(|transaction| {
        let mut slug = game::name_for(premise);
        for _ in 0..10 {
            let taken: bool = transaction.query_row("SELECT EXISTS (SELECT 1 FROM games WHERE slug = ?1)", params![slug], |row| row.get(0))?;
            if !taken {
                break;
            }
            slug = game::name_for(premise);
        }
        let party = game::players(&[(owner_id.to_string(), owner_name.to_string())]);
        let state = game::Game::new(slug.clone(), premise.to_string(), &party).state;
        transaction.execute(
            "INSERT INTO games (slug, premise, owner_id, status, round, state_json, created_at, updated_at, tileset, prompt_id) \
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?6, ?7, ?8)",
            params![slug, premise, owner_id, LOBBY, serde_json::to_string(&state)?, now, new.tileset, new.prompt_id],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO game_members (game_id, user_id, role, name, entity_id, joined_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, owner_id, OWNER, owner_name, party[0].entity_id, now],
        )?;
        Ok(id)
    })?;
    by_id(db, id)?.context("the new game vanished")
}

pub fn by_id(db: &Database, id: i64) -> Result<Option<GameRow>> {
    db.with(|connection| connection.query_row(&format!("SELECT {GAME_COLUMNS} FROM games WHERE id = ?1"), params![id], read_game).optional())?
        .map(with_state)
        .transpose()
}

pub fn by_slug(db: &Database, slug: &str) -> Result<Option<GameRow>> {
    db.with(|connection| connection.query_row(&format!("SELECT {GAME_COLUMNS} FROM games WHERE slug = ?1"), params![slug], read_game).optional())?
        .map(with_state)
        .transpose()
}

/// The game a spectator link is for, if the link is still on.
pub fn by_watch_token(db: &Database, token: &str) -> Result<Option<GameRow>> {
    db.with(|connection| connection.query_row(&format!("SELECT {GAME_COLUMNS} FROM games WHERE watch_token = ?1"), params![token], read_game).optional())?
        .map(with_state)
        .transpose()
}

/// The token in a game's spectator link, if it has one.
///
/// Unlike invites and sessions, it's kept as it is rather than hashed, so the party
/// can copy the link again whenever they like. A copy of the database already holds
/// everything the link shows, so the link gives nobody holding one anything more.
pub fn watch_token(db: &Database, game_id: i64) -> Result<Option<String>> {
    db.with(|connection| connection.query_row("SELECT watch_token FROM games WHERE id = ?1", params![game_id], |row| row.get(0)))
}

/// Gives a game a new spectator link, which stops the old one working, or with
/// `None`, turns its link off.
pub fn set_watch_token(db: &Database, game_id: i64, token: Option<&str>) -> Result<()> {
    db.with(|connection| connection.execute("UPDATE games SET watch_token = ?2 WHERE id = ?1", params![game_id, token]))?;
    Ok(())
}

pub fn active(db: &Database) -> Result<Vec<GameRow>> {
    let rows = db.with(|connection| {
        connection.prepare(&format!("SELECT {GAME_COLUMNS} FROM games WHERE status = ?1"))?.query_map(params![ACTIVE], read_game)?.collect::<rusqlite::Result<Vec<_>>>()
    })?;
    rows.into_iter().map(with_state).collect()
}

/// Games not yet over, all told and owned by `owner_id`.
pub fn running_counts(db: &Database, owner_id: i64) -> Result<(usize, usize)> {
    db.with(|connection| {
        let all: i64 = connection.query_row("SELECT COUNT(*) FROM games WHERE status != ?1", params![OVER], |row| row.get(0))?;
        let owned: i64 = connection.query_row("SELECT COUNT(*) FROM games WHERE status != ?1 AND owner_id = ?2", params![OVER, owner_id], |row| row.get(0))?;
        Ok((all as usize, owned as usize))
    })
}

/// The games a user belongs to, most recently changed first, with their role.
pub fn for_user(db: &Database, user_id: i64) -> Result<Vec<(GameRow, String)>> {
    let columns = GAME_COLUMNS.split(", ").map(|column| format!("games.{column}")).collect::<Vec<_>>().join(", ");
    let rows = db.with(|connection| {
        connection
            .prepare(&format!(
                "SELECT {columns}, game_members.role FROM games JOIN game_members ON game_members.game_id = games.id \
                 WHERE game_members.user_id = ?1 ORDER BY games.updated_at DESC"
            ))?
            // The role comes after the game's own columns.
            .query_map(params![user_id], |row| Ok((read_game(row)?, row.get::<_, String>(GAME_COLUMNS.split(", ").count())?)))?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    rows.into_iter().map(|(game, role)| Ok((with_state(game)?, role))).collect()
}

pub fn members(db: &Database, game_id: i64) -> Result<Vec<Member>> {
    db.with(|connection| members_in(connection, game_id))
}

fn members_in(connection: &Connection, game_id: i64) -> rusqlite::Result<Vec<Member>> {
    connection
        .prepare("SELECT user_id, role, name, entity_id, joined_at, notify FROM game_members WHERE game_id = ?1 ORDER BY joined_at, user_id")?
        .query_map(params![game_id], |row| {
            Ok(Member { user_id: row.get(0)?, role: row.get(1)?, name: row.get(2)?, entity_id: row.get(3)?, joined_at: row.get(4)?, notify: row.get(5)? })
        })?
        .collect()
}

pub fn member(db: &Database, game_id: i64, user_id: i64) -> Result<Option<Member>> {
    Ok(members(db, game_id)?.into_iter().find(|member| member.user_id == user_id))
}

/// Adds a member, with a map ID unlike anyone else's in the game. A game that has
/// begun puts their character on the map and tells the DM, through a note with the
/// next round's actions.
pub fn add_member(db: &Database, game: &GameRow, user_id: i64, name: &str) -> Result<Member> {
    let now = now_ms();
    db.transaction(|transaction| {
        let mut party: Vec<(String, String)> = members_in(transaction, game.id)?.iter().map(|member| (member.user_id.to_string(), member.name.clone())).collect();
        party.push((user_id.to_string(), name.to_string()));
        let mut players = game::players(&party);
        let mut player = players.pop().context("no player")?;
        // Something else on the map may already have the ID.
        let base = player.entity_id.clone();
        let mut n = 2;
        while game.status == ACTIVE && game.state.entity(&player.entity_id).is_some() {
            player.entity_id = format!("{base}{n}");
            n += 1;
        }
        transaction.execute(
            "INSERT INTO game_members (game_id, user_id, role, name, entity_id, joined_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![game.id, user_id, PLAYER, name, player.entity_id, now],
        )?;
        if game.status == ACTIVE {
            let mut state = game.state.clone();
            state.add_player(&player.user_id, name, &player.entity_id);
            transaction.execute("UPDATE games SET state_json = ?2, updated_at = ?3 WHERE id = ?1", params![game.id, serde_json::to_string(&state)?, now])?;
            let note = format!("{name} joins the party. Their character, \"{}\", is on the map; bring them into the story.", player.entity_id);
            insert_action(transaction, game.id, &Action::new(SYSTEM, &note, now))?;
        }
        Ok(Member { user_id, role: PLAYER.to_string(), name: name.to_string(), entity_id: player.entity_id, joined_at: now, notify: false })
    })
}

/// Moves a game from its lobby to play, with the whole party on the map.
pub fn start(db: &Database, game: &GameRow) -> Result<bool> {
    let now = now_ms();
    db.transaction(|transaction| {
        let party: Vec<Player> = members_in(transaction, game.id)?.iter().map(Member::player).collect();
        let state = game::Game::new(game.slug.clone(), game.premise.clone(), &party).state;
        let changed = transaction.execute(
            "UPDATE games SET status = ?2, state_json = ?3, updated_at = ?4 WHERE id = ?1 AND status = ?5",
            params![game.id, ACTIVE, serde_json::to_string(&state)?, now, LOBBY],
        )?;
        Ok(changed == 1)
    })
}

pub fn end(db: &Database, game_id: i64) -> Result<bool> {
    let changed = db.with(|connection| connection.execute("UPDATE games SET status = ?2, updated_at = ?3 WHERE id = ?1 AND status != ?2", params![game_id, OVER, now_ms()]))?;
    Ok(changed == 1)
}

fn insert_action(connection: &Connection, game_id: i64, action: &Action) -> rusqlite::Result<()> {
    connection.execute(
        "INSERT INTO game_actions (game_id, user_id, text, sent_at_ms) VALUES (?1, ?2, ?3, ?4)",
        params![game_id, action.user_id, action.text, action.sent_at_ms],
    )?;
    Ok(())
}

pub fn add_action(db: &Database, game_id: i64, action: &Action) -> Result<()> {
    db.with(|connection| insert_action(connection, game_id, action))
}

pub fn pending_actions(db: &Database, game_id: i64) -> Result<Vec<Action>> {
    db.with(|connection| {
        connection
            .prepare("SELECT user_id, text, sent_at_ms FROM game_actions WHERE game_id = ?1 ORDER BY id")?
            .query_map(params![game_id], |row| Ok(Action { user_id: row.get(0)?, text: row.get(1)?, sent_at_ms: row.get(2)? }))?
            .collect()
    })
}

/// Takes the waiting actions for a round, so new ones wait for the next.
pub fn take_actions(db: &Database, game_id: i64) -> Result<Vec<Action>> {
    db.transaction(|transaction| {
        let actions = transaction
            .prepare("SELECT user_id, text, sent_at_ms FROM game_actions WHERE game_id = ?1 ORDER BY id")?
            .query_map(params![game_id], |row| Ok(Action { user_id: row.get(0)?, text: row.get(1)?, sent_at_ms: row.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        transaction.execute("DELETE FROM game_actions WHERE game_id = ?1", params![game_id])?;
        Ok(actions)
    })
}

/// Puts back the actions of a round that wasn't played, ahead of any sent since.
pub fn restore_actions(db: &Database, game_id: i64, actions: &[Action]) -> Result<()> {
    db.transaction(|transaction| {
        let newer = transaction
            .prepare("SELECT user_id, text, sent_at_ms FROM game_actions WHERE game_id = ?1 ORDER BY id")?
            .query_map(params![game_id], |row| Ok(Action { user_id: row.get(0)?, text: row.get(1)?, sent_at_ms: row.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        transaction.execute("DELETE FROM game_actions WHERE game_id = ?1", params![game_id])?;
        for action in actions.iter().chain(&newer) {
            insert_action(transaction, game_id, action)?;
        }
        Ok(())
    })
}

/// Records a played round and the world after it, and ends the game if it's over.
/// Returns the round's event, written in the same transaction.
/// Records a round played: the round, the world after it (the game's), and the world
/// before it (`game.state`), kept so an admin can undo it.
pub fn finish_round(db: &Database, game: &GameRow, played: &PlayedRound, state: &GameState, over: bool, event: &Value) -> Result<i64> {
    let now = now_ms();
    let before = serde_json::to_string(&game.state)?;
    db.transaction(|transaction| {
        transaction.execute(
            "INSERT INTO game_rounds (game_id, round, actions_json, narration, summary, rolls_json, suggestions_json, effects_json, speech_json, created_at, state_before_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                game.id,
                played.round,
                serde_json::to_string(&played.actions)?,
                played.narration,
                played.summary,
                serde_json::to_string(&played.rolls)?,
                serde_json::to_string(&played.suggestions)?,
                serde_json::to_string(&played.effects)?,
                serde_json::to_string(&played.speech)?,
                now,
                before
            ],
        )?;
        transaction.execute(
            "UPDATE games SET round = ?2, state_json = ?3, status = ?4, updated_at = ?5 WHERE id = ?1",
            params![game.id, game.round + 1, serde_json::to_string(state)?, if over { OVER } else { ACTIVE }, now],
        )?;
        crate::hub::insert_event(transaction, game.id, "round_played", event)
    })
}

pub fn rounds(db: &Database, game_id: i64) -> Result<Vec<PlayedRound>> {
    let rows = db.with(|connection| {
        connection
            .prepare("SELECT round, actions_json, narration, summary, rolls_json, suggestions_json, effects_json, speech_json FROM game_rounds WHERE game_id = ?1 ORDER BY round")?
            .query_map(params![game_id], |row| {
                Ok((row.get::<_, u32>(0)?, row.get::<_, String>(1)?, row.get(2)?, row.get(3)?, row.get::<_, String>(4)?, row.get::<_, String>(5)?, row.get::<_, String>(6)?, row.get::<_, String>(7)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    rows.into_iter()
        .map(|(round, actions, narration, summary, rolls, suggestions, effects, speech)| {
            Ok(PlayedRound {
                round,
                actions: serde_json::from_str(&actions)?,
                narration,
                summary,
                rolls: read_rolls(&rolls)?,
                suggestions: serde_json::from_str(&suggestions)?,
                effects: serde_json::from_str(&effects)?,
                speech: serde_json::from_str(&speech)?,
            })
        })
        .collect()
}

/// Devices one player can have notifications on: past this, the oldest is dropped.
const MAX_DEVICES: i64 = 10;

/// Remembers a device for a player's notifications. An endpoint already known (the
/// same browser) is updated, and moves to whoever signed in on it last.
pub fn save_subscription(db: &Database, user_id: i64, subscription: &Subscription) -> Result<()> {
    db.with(|connection| {
        connection.execute(
            "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth, created_at) VALUES (?1, ?2, ?3, ?4, ?5) \
             ON CONFLICT (endpoint) DO UPDATE SET user_id = excluded.user_id, p256dh = excluded.p256dh, auth = excluded.auth",
            params![user_id, subscription.endpoint, subscription.keys.p256dh, subscription.keys.auth, now_ms()],
        )?;
        connection.execute(
            "DELETE FROM push_subscriptions WHERE user_id = ?1 AND id NOT IN \
             (SELECT id FROM push_subscriptions WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![user_id, MAX_DEVICES],
        )?;
        Ok(())
    })?;
    Ok(())
}

/// Forgets a device: `user_id` for a player turning it off, or None when the push
/// service says it's gone.
pub fn delete_subscription(db: &Database, endpoint: &str, user_id: Option<i64>) -> Result<()> {
    db.with(|connection| match user_id {
        Some(user_id) => connection.execute("DELETE FROM push_subscriptions WHERE endpoint = ?1 AND user_id = ?2", params![endpoint, user_id]),
        None => connection.execute("DELETE FROM push_subscriptions WHERE endpoint = ?1", params![endpoint]),
    })?;
    Ok(())
}

pub fn set_notify(db: &Database, game_id: i64, user_id: i64, on: bool) -> Result<()> {
    db.with(|connection| connection.execute("UPDATE game_members SET notify = ?3 WHERE game_id = ?1 AND user_id = ?2", params![game_id, user_id, on]))?;
    Ok(())
}

/// Every device of every member who wants to hear about a game.
pub fn push_targets(db: &Database, game_id: i64) -> Result<Vec<(i64, Subscription)>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT push_subscriptions.user_id, endpoint, p256dh, auth FROM push_subscriptions \
                 JOIN game_members ON game_members.user_id = push_subscriptions.user_id \
                 WHERE game_members.game_id = ?1 AND game_members.notify = 1",
            )?
            .query_map(params![game_id], |row| {
                Ok((row.get(0)?, Subscription { endpoint: row.get(1)?, keys: Keys { p256dh: row.get(2)?, auth: row.get(3)? } }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
    })
}

/// A round's rolls: objects now, or one-line text for rounds played before each
/// die's face was kept. A line that can't be read is left out rather than losing
/// the round.
fn read_rolls(json: &str) -> Result<Vec<Roll>> {
    let kept: Vec<Value> = serde_json::from_str(json)?;
    Ok(kept
        .into_iter()
        .filter_map(|roll| match roll {
            Value::String(line) => Roll::from_line(&line),
            other => serde_json::from_value(other).ok(),
        })
        .collect())
}

/// Played rounds as the engine's prompt wants them.
pub fn engine_rounds(rounds: &[PlayedRound]) -> Vec<Round> {
    rounds
        .iter()
        .map(|round| Round { round: round.round, actions: round.actions.clone(), narration: round.narration.clone(), summary: round.summary.clone() })
        .collect()
}

pub fn log(db: &Database, game_id: i64, round: u32, kind: &str, user_id: Option<&str>, data: &Value) -> Result<()> {
    db.with(|connection| {
        connection.execute(
            "INSERT INTO game_log (game_id, round, kind, user_id, data_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![game_id, round, kind, user_id, data.to_string(), now_ms()],
        )
    })?;
    Ok(())
}

/// A game log's entries, oldest first: one round's, or every one.
pub fn log_entries(db: &Database, game_id: i64, round: Option<u32>) -> Result<Vec<Value>> {
    let rows = db.with(|connection| {
        connection
            .prepare("SELECT id, created_at, round, kind, user_id, data_json FROM game_log WHERE game_id = ?1 AND (?2 IS NULL OR round = ?2) ORDER BY id")?
            .query_map(params![game_id, round], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, u32>(2)?, row.get::<_, String>(3)?, row.get::<_, Option<String>>(4)?, row.get::<_, String>(5)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    rows.into_iter()
        .map(|(id, at, round, kind, user_id, data)| Ok(json!({"id": id, "at": at, "round": round, "kind": kind, "user_id": user_id, "data": serde_json::from_str::<Value>(&data)?})))
        .collect()
}

/// What a game's log holds for each round: how many entries, and how many calls to
/// the Messages API.
pub fn log_rounds(db: &Database, game_id: i64) -> Result<Vec<Value>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT round, COUNT(*), SUM(kind = 'api'), SUM(LENGTH(data_json)), MIN(created_at) FROM game_log WHERE game_id = ?1 GROUP BY round ORDER BY round",
            )?
            .query_map(params![game_id], |row| {
                Ok(json!({"round": row.get::<_, u32>(0)?, "entries": row.get::<_, i64>(1)?, "api_calls": row.get::<_, i64>(2)?, "bytes": row.get::<_, i64>(3)?, "at": row.get::<_, i64>(4)?}))
            })?
            .collect()
    })
}

/// The game log as JSON lines, oldest first.
pub fn log_lines(db: &Database, game_id: i64) -> Result<String> {
    let rows = db.with(|connection| {
        connection
            .prepare("SELECT created_at, round, kind, user_id, data_json FROM game_log WHERE game_id = ?1 ORDER BY id")?
            .query_map(params![game_id], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, u32>(1)?, row.get::<_, String>(2)?, row.get::<_, Option<String>>(3)?, row.get::<_, String>(4)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    let mut out = String::new();
    for (at, round, kind, user_id, data) in rows {
        let data: Value = serde_json::from_str(&data)?;
        out.push_str(&serde_json::json!({"at": at, "round": round, "kind": kind, "user_id": user_id, "data": data}).to_string());
        out.push('\n');
    }
    Ok(out)
}

const INVITE_TTL_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// A new invite token for a game, good for `uses` joins over a week.
pub fn create_invite(db: &Database, game_id: i64, created_by: i64, uses: u32) -> Result<String> {
    let (token, now) = (secret::token(), now_ms());
    db.with(|connection| {
        connection.execute(
            "INSERT INTO invites (token_hash, game_id, created_by, uses_left, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![secret::hash(&token), game_id, created_by, uses, now, now + INVITE_TTL_MS],
        )
    })?;
    Ok(token)
}

/// Uses up one join from an invite to this game, if it's still good.
pub fn redeem_invite(db: &Database, game_id: i64, token: &str) -> Result<bool> {
    let changed = db.with(|connection| {
        connection.execute(
            "UPDATE invites SET uses_left = uses_left - 1 WHERE token_hash = ?1 AND game_id = ?2 AND uses_left > 0 AND expires_at > ?3",
            params![secret::hash(token), game_id, now_ms()],
        )
    })?;
    Ok(changed == 1)
}

/// Notes what an attempt at a round cost, charged to the game and its owner.
pub fn record_spend(db: &Database, game: &GameRow, cost_usd: f64) -> Result<()> {
    db.with(|connection| {
        connection.execute(
            "INSERT INTO spend (game_id, owner_id, round, cost_usd, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![game.id, game.owner_id, game.round, cost_usd, now_ms()],
        )
    })?;
    Ok(())
}

/// What a game's rounds have cost so far.
pub fn game_spend(db: &Database, game_id: i64) -> Result<f64> {
    db.with(|connection| connection.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM spend WHERE game_id = ?1", params![game_id], |row| row.get(0)))
}

/// What the games a user owns have cost since `since`.
pub fn owner_spend_since(db: &Database, owner_id: i64, since: i64) -> Result<f64> {
    db.with(|connection| {
        connection.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM spend WHERE owner_id = ?1 AND created_at > ?2", params![owner_id, since], |row| row.get(0))
    })
}

/// The world after each round still standing (before `round`), as logged, oldest
/// first: what the journal is built from. A round tried again, or undone and played
/// again, is there more than once, the latest last.
pub fn logged_worlds(db: &Database, game_id: i64, round: u32) -> Result<Vec<(u32, GameState)>> {
    let rows: Vec<(u32, String)> = db.with(|connection| {
        connection
            .prepare("SELECT round, data_json FROM game_log WHERE game_id = ?1 AND kind = 'state' AND round < ?2 ORDER BY id")?
            .query_map(params![game_id, round], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    })?;
    Ok(rows.into_iter().filter_map(|(round, json)| serde_json::from_str(&json).ok().map(|world| (round, world))).collect())
}

/// A player's own daily budget, if an admin set one.
pub fn user_daily_budget(db: &Database, user_id: i64) -> Result<Option<f64>> {
    Ok(db.with(|connection| connection.query_row("SELECT daily_cost_usd FROM users WHERE id = ?1", params![user_id], |row| row.get(0)).optional())?.flatten())
}

pub fn set_user_daily_budget(db: &Database, user_id: i64, budget: Option<f64>) -> Result<bool> {
    Ok(db.with(|connection| connection.execute("UPDATE users SET daily_cost_usd = ?2 WHERE id = ?1", params![user_id, budget]))? == 1)
}

pub fn set_game_budget(db: &Database, game_id: i64, budget: Option<f64>) -> Result<()> {
    db.with(|connection| connection.execute("UPDATE games SET cost_limit_usd = ?2 WHERE id = ?1", params![game_id, budget]))?;
    Ok(())
}

/// Puts a game's world right, as an admin changed it.
pub fn save_state(db: &Database, game_id: i64, state: &GameState, event: &Value) -> Result<i64> {
    let json = serde_json::to_string(state)?;
    db.transaction(|transaction| {
        transaction.execute("UPDATE games SET state_json = ?2, updated_at = ?3 WHERE id = ?1", params![game_id, json, now_ms()])?;
        crate::hub::insert_event(transaction, game_id, "world_changed", event)
    })
}

/// The world before a round, if it was kept (rounds before this was kept weren't).
pub fn state_before(db: &Database, game_id: i64, round: u32) -> Result<Option<GameState>> {
    let json: Option<Option<String>> = db.with(|connection| {
        connection.query_row("SELECT state_before_json FROM game_rounds WHERE game_id = ?1 AND round = ?2", params![game_id, round], |row| row.get(0)).optional()
    })?;
    json.flatten().map(|json| serde_json::from_str(&json).context("a round's earlier world is broken")).transpose()
}

/// Undoes a game's rounds from `round` on: the world goes back to how it was
/// before it, those rounds and any waiting actions are dropped, and the game is
/// on again if it had ended.
pub fn rewind(db: &Database, game_id: i64, round: u32, state: &GameState, event: &Value) -> Result<i64> {
    let json = serde_json::to_string(state)?;
    db.transaction(|transaction| {
        transaction.execute("DELETE FROM game_rounds WHERE game_id = ?1 AND round >= ?2", params![game_id, round])?;
        transaction.execute("DELETE FROM game_actions WHERE game_id = ?1", params![game_id])?;
        transaction.execute("UPDATE games SET state_json = ?2, round = ?3, status = ?4, updated_at = ?5 WHERE id = ?1", params![game_id, json, round, ACTIVE, now_ms()])?;
        crate::hub::insert_event(transaction, game_id, "rewound", event)
    })
}

/// One attempt at a round, in numbers.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RoundStat {
    pub game: String,
    pub round: u32,
    pub played: bool,
    pub model: String,
    pub cost_usd: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub requests: u32,
    pub ms: u64,
    pub refused: u32,
    pub issues: Vec<String>,
    pub at: i64,
}

pub fn record_round_stat(db: &Database, game_id: i64, stat: &RoundStat) -> Result<()> {
    db.with(|connection| {
        connection.execute(
            "INSERT INTO round_stats (game_id, round, played, model, cost_usd, input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, requests, ms, refused, issues_json, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                game_id,
                stat.round,
                stat.played,
                stat.model,
                stat.cost_usd,
                stat.input_tokens as i64,
                stat.output_tokens as i64,
                stat.cache_read_tokens as i64,
                stat.cache_write_tokens as i64,
                stat.requests,
                stat.ms as i64,
                stat.refused,
                serde_json::to_string(&stat.issues).unwrap_or_else(|_| "[]".into()),
                now_ms()
            ],
        )
    })?;
    Ok(())
}

const STAT_COLUMNS: &str = "g.slug, s.round, s.played, s.model, s.cost_usd, s.input_tokens, s.output_tokens, s.cache_read_tokens, s.cache_write_tokens, s.requests, s.ms, s.refused, s.issues_json, s.created_at";

fn read_stat(row: &Row<'_>) -> rusqlite::Result<RoundStat> {
    let issues: String = row.get(12)?;
    Ok(RoundStat {
        game: row.get(0)?,
        round: row.get(1)?,
        played: row.get(2)?,
        model: row.get(3)?,
        cost_usd: row.get(4)?,
        input_tokens: row.get::<_, i64>(5)? as u64,
        output_tokens: row.get::<_, i64>(6)? as u64,
        cache_read_tokens: row.get::<_, i64>(7)? as u64,
        cache_write_tokens: row.get::<_, i64>(8)? as u64,
        requests: row.get(9)?,
        ms: row.get::<_, i64>(10)? as u64,
        refused: row.get(11)?,
        issues: serde_json::from_str(&issues).unwrap_or_default(),
        at: row.get(13)?,
    })
}

/// A game's rounds in numbers, every attempt, in order.
pub fn round_stats(db: &Database, game_id: i64) -> Result<Vec<RoundStat>> {
    db.with(|connection| {
        connection
            .prepare(&format!("SELECT {STAT_COLUMNS} FROM round_stats s JOIN games g ON g.id = s.game_id WHERE s.game_id = ?1 ORDER BY s.id"))?
            .query_map(params![game_id], read_stat)?
            .collect()
    })
}

/// Rounds since `since` that stand out: the dearest, the slowest, those that
/// failed, and those with refused tool calls or issues found, each list at most
/// `limit` long; and the totals they're out of.
pub fn outliers(db: &Database, since: i64, limit: u32) -> Result<Value> {
    db.with(|connection| {
        let list = |order_and_filter: &str| -> rusqlite::Result<Vec<RoundStat>> {
            connection
                .prepare(&format!("SELECT {STAT_COLUMNS} FROM round_stats s JOIN games g ON g.id = s.game_id WHERE s.created_at > ?1 {order_and_filter} LIMIT ?2"))?
                .query_map(params![since, limit], read_stat)?
                .collect()
        };
        let dearest = list("ORDER BY s.cost_usd DESC")?;
        let slowest = list("ORDER BY s.ms DESC")?;
        let failed = list("AND s.played = 0 ORDER BY s.created_at DESC")?;
        let refused = list("AND s.refused > 0 ORDER BY s.refused DESC, s.created_at DESC")?;
        let issues = list("AND s.issues_json != '[]' ORDER BY s.created_at DESC")?;
        let totals = connection.query_row(
            "SELECT COUNT(*), COALESCE(SUM(cost_usd), 0), COALESCE(AVG(cost_usd), 0), COALESCE(AVG(ms), 0), COALESCE(SUM(input_tokens), 0), COALESCE(SUM(cache_read_tokens), 0), COALESCE(SUM(cache_write_tokens), 0), COALESCE(SUM(output_tokens), 0), COALESCE(SUM(1 - played), 0) FROM round_stats WHERE created_at > ?1",
            params![since],
            |row| {
                let (input, read, write): (i64, i64, i64) = (row.get(4)?, row.get(5)?, row.get(6)?);
                let all = (input + read + write).max(1) as f64;
                Ok(json!({
                    "attempts": row.get::<_, i64>(0)?, "cost_usd": row.get::<_, f64>(1)?, "average_cost_usd": row.get::<_, f64>(2)?,
                    "average_ms": row.get::<_, f64>(3)?, "output_tokens": row.get::<_, i64>(7)?, "failed": row.get::<_, i64>(8)?,
                    "cache_read_share": read as f64 / all, "cache_write_share": write as f64 / all,
                }))
            },
        )?;
        Ok(json!({"totals": totals, "dearest": dearest, "slowest": slowest, "failed": failed, "refused": refused, "issues": issues}))
    })
}

/// Clears out what's no longer any use: expired sessions, sign-ins and invites.
/// Returns how many rows went.
pub fn clean_up(db: &Database) -> Result<usize> {
    let now = now_ms();
    db.with(|connection| {
        let sessions = connection.execute("DELETE FROM sessions WHERE expires_at < ?1", params![now])?;
        // Kept a day past expiry, so the per-address sign-in limit still sees them.
        let logins = connection.execute("DELETE FROM login_tokens WHERE expires_at < ?1", params![now - 24 * 60 * 60 * 1000])?;
        let invites = connection.execute("DELETE FROM invites WHERE expires_at < ?1 OR uses_left <= 0", params![now])?;
        Ok(sessions + logins + invites)
    })
}

pub fn load_usage(db: &Database) -> Result<Option<dm_claude::usage::UsageSnapshot>> {
    let json: Option<String> = db.with(|connection| connection.query_row("SELECT snapshot_json FROM usage WHERE id = 1", [], |row| row.get(0)).optional())?;
    json.map(|json| serde_json::from_str(&json).context("the saved usage is broken")).transpose()
}

pub fn save_usage(db: &Database, snapshot: &dm_claude::usage::UsageSnapshot) -> Result<()> {
    let json = serde_json::to_string(snapshot)?;
    db.with(|connection| connection.execute("INSERT INTO usage (id, snapshot_json) VALUES (1, ?1) ON CONFLICT (id) DO UPDATE SET snapshot_json = excluded.snapshot_json", params![json]))?;
    Ok(())
}

/// How long a "no" stands before the same person can ask again.
pub const DENIED_FOR_MS: i64 = 24 * 60 * 60 * 1000;
pub const PENDING: &str = "pending";
pub const APPROVED: &str = "approved";
pub const DENIED: &str = "denied";

#[derive(Debug, Clone, Serialize)]
pub struct JoinRequest {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub status: String,
    pub created_at: i64,
    /// Who approved or denied it.
    pub decided_by: Option<String>,
}

const REQUEST_COLUMNS: &str = "join_requests.id, join_requests.user_id, COALESCE(users.display_name, ''), join_requests.status,      join_requests.created_at, (SELECT display_name FROM users AS decider WHERE decider.id = join_requests.decided_by)";

fn read_request(row: &Row<'_>) -> rusqlite::Result<JoinRequest> {
    Ok(JoinRequest { id: row.get(0)?, user_id: row.get(1)?, name: row.get(2)?, status: row.get(3)?, created_at: row.get(4)?, decided_by: row.get(5)? })
}

pub fn pending_requests(db: &Database, game_id: i64) -> Result<Vec<JoinRequest>> {
    db.with(|connection| {
        connection
            .prepare(&format!(
                "SELECT {REQUEST_COLUMNS} FROM join_requests JOIN users ON users.id = join_requests.user_id \
                 WHERE join_requests.game_id = ?1 AND join_requests.status = ?2 ORDER BY join_requests.id"
            ))?
            .query_map(params![game_id, PENDING], read_request)?
            .collect()
    })
}

/// A user's latest request to join a game, if they've made one.
pub fn latest_request(db: &Database, game_id: i64, user_id: i64) -> Result<Option<JoinRequest>> {
    db.with(|connection| {
        connection
            .query_row(
                &format!(
                    "SELECT {REQUEST_COLUMNS} FROM join_requests JOIN users ON users.id = join_requests.user_id \
                     WHERE join_requests.game_id = ?1 AND join_requests.user_id = ?2 ORDER BY join_requests.id DESC LIMIT 1"
                ),
                params![game_id, user_id],
                read_request,
            )
            .optional()
    })
}

pub fn request_by_id(db: &Database, game_id: i64, id: i64) -> Result<Option<JoinRequest>> {
    db.with(|connection| {
        connection
            .query_row(
                &format!("SELECT {REQUEST_COLUMNS} FROM join_requests JOIN users ON users.id = join_requests.user_id WHERE join_requests.game_id = ?1 AND join_requests.id = ?2"),
                params![game_id, id],
                read_request,
            )
            .optional()
    })
}

/// Asks to join, or returns the request already waiting. True if it's new.
pub fn request_to_join(db: &Database, game_id: i64, user_id: i64) -> Result<(JoinRequest, bool)> {
    let added = db.with(|connection| {
        connection.execute(
            "INSERT INTO join_requests (game_id, user_id, status, created_at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
            params![game_id, user_id, PENDING, now_ms()],
        )
    })?;
    Ok((latest_request(db, game_id, user_id)?.context("the request vanished")?, added == 1))
}

/// Settles a waiting request. Only the first decision counts: anyone deciding after
/// that gets `false`.
pub fn decide_request(db: &Database, game_id: i64, id: i64, approve: bool, decided_by: i64) -> Result<bool> {
    let changed = db.with(|connection| {
        connection.execute(
            "UPDATE join_requests SET status = ?3, decided_by = ?4, decided_at = ?5 WHERE game_id = ?1 AND id = ?2 AND status = ?6",
            params![game_id, id, if approve { APPROVED } else { DENIED }, decided_by, now_ms(), PENDING],
        )
    })?;
    Ok(changed == 1)
}

/// Withdraws whatever request a new member had waiting, since they're in now.
pub fn settle_requests_for(db: &Database, game_id: i64, user_id: i64) -> Result<()> {
    db.with(|connection| {
        connection.execute(
            "UPDATE join_requests SET status = ?3, decided_at = ?4 WHERE game_id = ?1 AND user_id = ?2 AND status = ?5",
            params![game_id, user_id, APPROVED, now_ms(), PENDING],
        )
    })?;
    Ok(())
}

pub fn invite_email(db: &Database, game_id: i64, email: &str, invited_by: i64) -> Result<bool> {
    let added = db.with(|connection| {
        connection.execute(
            "INSERT INTO email_invites (game_id, email, invited_by, created_at) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
            params![game_id, email, invited_by, now_ms()],
        )
    })?;
    Ok(added == 1)
}

pub fn email_invites_today(db: &Database, game_id: i64) -> Result<usize> {
    let count: i64 = db.with(|connection| {
        connection.query_row("SELECT COUNT(*) FROM email_invites WHERE game_id = ?1 AND created_at > ?2", params![game_id, now_ms() - DENIED_FOR_MS], |row| row.get(0))
    })?;
    Ok(count as usize)
}

/// Whether an address was invited, and if so, by whom.
pub fn email_invited_by(db: &Database, game_id: i64, email: &str) -> Result<Option<String>> {
    db.with(|connection| {
        connection
            .query_row(
                "SELECT COALESCE(users.display_name, 'Someone') FROM email_invites JOIN users ON users.id = email_invites.invited_by \
                 WHERE email_invites.game_id = ?1 AND email_invites.email = ?2",
                params![game_id, email],
                |row| row.get(0),
            )
            .optional()
    })
}

pub fn use_email_invite(db: &Database, game_id: i64, email: &str) -> Result<bool> {
    let removed = db.with(|connection| connection.execute("DELETE FROM email_invites WHERE game_id = ?1 AND email = ?2", params![game_id, email]))?;
    Ok(removed == 1)
}

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub text: String,
    pub at: i64,
}

/// Saves a chat message under the name the sender plays with in this game.
pub fn add_chat(db: &Database, game_id: i64, member: &Member, text: &str) -> Result<ChatMessage> {
    let at = now_ms();
    let id = db.with(|connection| {
        connection.execute("INSERT INTO chat_messages (game_id, user_id, text, created_at) VALUES (?1, ?2, ?3, ?4)", params![game_id, member.user_id, text, at])?;
        Ok(connection.last_insert_rowid())
    })?;
    Ok(ChatMessage { id, user_id: member.user_id, name: member.name.clone(), text: text.to_string(), at })
}

/// Up to `limit` messages before `before` (or the latest), oldest first.
pub fn chat(db: &Database, game_id: i64, before: Option<i64>, limit: usize) -> Result<Vec<ChatMessage>> {
    let mut messages = db.with(|connection| {
        connection
            .prepare(
                "SELECT chat_messages.id, chat_messages.user_id, COALESCE(game_members.name, users.display_name, 'Someone'), chat_messages.text, chat_messages.created_at \
                 FROM chat_messages JOIN users ON users.id = chat_messages.user_id \
                 LEFT JOIN game_members ON game_members.game_id = chat_messages.game_id AND game_members.user_id = chat_messages.user_id \
                 WHERE chat_messages.game_id = ?1 AND chat_messages.id < ?2 ORDER BY chat_messages.id DESC LIMIT ?3",
            )?
            .query_map(params![game_id, before.unwrap_or(i64::MAX), limit as i64], |row| {
                Ok(ChatMessage { id: row.get(0)?, user_id: row.get(1)?, name: row.get(2)?, text: row.get(3)?, at: row.get(4)? })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    messages.reverse();
    Ok(messages)
}

/// How many messages a user has sent to a game since `since`.
pub fn chat_count_since(db: &Database, game_id: i64, user_id: i64, since: i64) -> Result<usize> {
    let count: i64 = db.with(|connection| {
        connection.query_row(
            "SELECT COUNT(*) FROM chat_messages WHERE game_id = ?1 AND user_id = ?2 AND created_at > ?3",
            params![game_id, user_id, since],
            |row| row.get(0),
        )
    })?;
    Ok(count as usize)
}

/// Counts across the whole server, for the admin panel.
#[derive(Debug, Clone, Serialize)]
pub struct Totals {
    pub users: i64,
    pub games: i64,
    /// Games not yet over.
    pub running: i64,
    pub rounds: i64,
    /// Every attempt at a round, played or not.
    pub cost_usd: f64,
}

pub fn totals(db: &Database) -> Result<Totals> {
    db.with(|connection| {
        let count = |sql: &str| connection.query_row(sql, [], |row| row.get::<_, i64>(0));
        Ok(Totals {
            users: count("SELECT COUNT(*) FROM users")?,
            games: count("SELECT COUNT(*) FROM games")?,
            running: connection.query_row("SELECT COUNT(*) FROM games WHERE status != ?1", params![OVER], |row| row.get(0))?,
            rounds: count("SELECT COUNT(*) FROM game_rounds")?,
            cost_usd: connection.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM spend", [], |row| row.get(0))?,
        })
    })
}

/// One day's new users and games, rounds played and spend, in UTC.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Day {
    /// Like 2026-11-11.
    pub day: String,
    pub users: i64,
    pub games: i64,
    pub rounds: i64,
    pub cost_usd: f64,
}

/// Each of the last `days` days, today last, including days when nothing happened.
pub fn days(db: &Database, days: u32) -> Result<Vec<Day>> {
    const DAY_MS: i64 = 24 * 60 * 60 * 1000;
    let today = now_ms().div_euclid(DAY_MS);
    let first = today - i64::from(days.max(1)) + 1;
    let since = first * DAY_MS;
    let mut out: Vec<Day> = (first..=today).map(|day| Day { day: day_name(day * DAY_MS), ..Day::default() }).collect();
    db.with(|connection| {
        // Each table's rows by day; each sum is a count, or spend for `spend`.
        for (table, sum) in [("users", "COUNT(*)"), ("games", "COUNT(*)"), ("game_rounds", "COUNT(*)"), ("spend", "SUM(cost_usd)")] {
            let sql = format!("SELECT created_at / {DAY_MS}, {sum} FROM {table} WHERE created_at >= ?1 GROUP BY 1");
            let rows = connection.prepare(&sql)?.query_map(params![since], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, f64>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            for (day, value) in rows {
                let Some(entry) = usize::try_from(day - first).ok().and_then(|index| out.get_mut(index)) else { continue };
                match table {
                    "users" => entry.users = value as i64,
                    "games" => entry.games = value as i64,
                    "game_rounds" => entry.rounds = value as i64,
                    _ => entry.cost_usd = value,
                }
            }
        }
        Ok(())
    })?;
    Ok(out)
}

/// A UTC date, like 2026-11-11, from milliseconds since 1970.
fn day_name(ms: i64) -> String {
    // Howard Hinnant's days-from-civil, inverted.
    let z = ms.div_euclid(24 * 60 * 60 * 1000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A game as the admin panel lists it.
#[derive(Debug, Clone, Serialize)]
pub struct RecentGame {
    pub slug: String,
    pub premise: String,
    pub status: String,
    pub round: u32,
    pub owner: String,
    pub players: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub cost_usd: f64,
}

/// The games played most recently, with what each has cost.
pub fn recent_games(db: &Database, limit: u32) -> Result<Vec<RecentGame>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT games.slug, games.premise, games.status, games.round, COALESCE(users.display_name, users.email),
                        (SELECT COUNT(*) FROM game_members WHERE game_members.game_id = games.id),
                        games.created_at, games.updated_at,
                        (SELECT COALESCE(SUM(cost_usd), 0) FROM spend WHERE spend.game_id = games.id)
                 FROM games JOIN users ON users.id = games.owner_id
                 ORDER BY games.updated_at DESC LIMIT ?1",
            )?
            .query_map(params![limit], |row| {
                Ok(RecentGame {
                    slug: row.get(0)?,
                    premise: row.get(1)?,
                    status: row.get(2)?,
                    round: row.get(3)?,
                    owner: row.get(4)?,
                    players: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                    cost_usd: row.get(8)?,
                })
            })?
            .collect()
    })
}

/// A player as the admin panel lists them: who they are, when they came and were
/// last seen, their games, and what the games they own have cost.
#[derive(Debug, Clone, Serialize)]
pub struct UserRow {
    pub id: i64,
    pub email: String,
    pub name: Option<String>,
    pub created_at: i64,
    /// Their latest request in any session, if they've ever signed in.
    pub last_seen: Option<i64>,
    pub games_owned: i64,
    pub games_joined: i64,
    /// Games they're in that aren't over.
    pub games_active: i64,
    pub actions: i64,
    pub chat_messages: i64,
    pub devices: i64,
    pub cost_usd: f64,
    pub cost_day_usd: f64,
    /// When an admin turned the account off, if they did.
    pub disabled_at: Option<i64>,
}

/// Every player, newest first: the admin panel's list.
pub fn users(db: &Database, now: i64) -> Result<Vec<UserRow>> {
    user_rows(db, now, None)
}

/// One player, as the admin panel lists them.
pub fn user(db: &Database, now: i64, id: i64) -> Result<Option<UserRow>> {
    Ok(user_rows(db, now, Some(id))?.into_iter().next())
}

fn user_rows(db: &Database, now: i64, only: Option<i64>) -> Result<Vec<UserRow>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT users.id, users.email, users.display_name, users.created_at,
                        (SELECT MAX(last_seen) FROM sessions WHERE sessions.user_id = users.id),
                        (SELECT COUNT(*) FROM games WHERE games.owner_id = users.id),
                        (SELECT COUNT(*) FROM game_members JOIN games ON games.id = game_members.game_id
                           WHERE game_members.user_id = users.id AND games.owner_id != users.id),
                        (SELECT COUNT(*) FROM game_members JOIN games ON games.id = game_members.game_id
                           WHERE game_members.user_id = users.id AND games.status != 'over'),
                        (SELECT COUNT(*) FROM game_rounds, json_each(game_rounds.actions_json) AS action
                           WHERE json_extract(action.value, '$.user_id') = CAST(users.id AS TEXT)),
                        (SELECT COUNT(*) FROM chat_messages WHERE chat_messages.user_id = users.id),
                        (SELECT COUNT(*) FROM push_subscriptions WHERE push_subscriptions.user_id = users.id),
                        (SELECT COALESCE(SUM(cost_usd), 0) FROM spend WHERE spend.owner_id = users.id),
                        (SELECT COALESCE(SUM(cost_usd), 0) FROM spend WHERE spend.owner_id = users.id AND spend.created_at >= ?1),
                        users.disabled_at
                 FROM users WHERE ?2 IS NULL OR users.id = ?2 ORDER BY users.created_at DESC, users.id DESC",
            )?
            .query_map(params![now - 86_400_000, only], |row| {
                Ok(UserRow {
                    id: row.get(0)?,
                    email: row.get(1)?,
                    name: row.get(2)?,
                    created_at: row.get(3)?,
                    last_seen: row.get(4)?,
                    games_owned: row.get(5)?,
                    games_joined: row.get(6)?,
                    games_active: row.get(7)?,
                    actions: row.get(8)?,
                    chat_messages: row.get(9)?,
                    devices: row.get(10)?,
                    cost_usd: row.get(11)?,
                    cost_day_usd: row.get(12)?,
                    disabled_at: row.get(13)?,
                })
            })?
            .collect()
    })
}

/// Turns an account off (ending its sessions, so it's signed out everywhere at once)
/// or back on. Says whether anything changed.
pub fn set_disabled(db: &Database, user_id: i64, disabled: bool) -> Result<bool> {
    db.transaction(|transaction| {
        let changed = if disabled {
            transaction.execute("UPDATE users SET disabled_at = ?2 WHERE id = ?1 AND disabled_at IS NULL", params![user_id, now_ms()])?
        } else {
            transaction.execute("UPDATE users SET disabled_at = NULL WHERE id = ?1 AND disabled_at IS NOT NULL", params![user_id])?
        };
        if disabled {
            transaction.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id])?;
        }
        Ok(changed == 1)
    })
}

/// A player's sessions: when each began, was last used, and ends.
#[derive(Debug, Clone, Serialize)]
pub struct SessionRow {
    pub created_at: i64,
    pub last_seen: i64,
    pub expires_at: i64,
}

pub fn sessions(db: &Database, user_id: i64) -> Result<Vec<SessionRow>> {
    db.with(|connection| {
        connection
            .prepare("SELECT created_at, last_seen, expires_at FROM sessions WHERE user_id = ?1 AND expires_at > ?2 ORDER BY last_seen DESC")?
            .query_map(params![user_id, now_ms()], |row| Ok(SessionRow { created_at: row.get(0)?, last_seen: row.get(1)?, expires_at: row.get(2)? }))?
            .collect()
    })
}

/// A device that gets a player's notifications: its push service's host, and when.
#[derive(Debug, Clone, Serialize)]
pub struct DeviceRow {
    pub service: String,
    pub created_at: i64,
}

pub fn devices(db: &Database, user_id: i64) -> Result<Vec<DeviceRow>> {
    db.with(|connection| {
        connection
            .prepare("SELECT endpoint, created_at FROM push_subscriptions WHERE user_id = ?1 ORDER BY created_at DESC")?
            .query_map(params![user_id], |row| {
                let endpoint: String = row.get(0)?;
                // Only the host: the rest of the address is the device's secret.
                let service = endpoint.split('/').nth(2).unwrap_or_default().to_string();
                Ok(DeviceRow { service, created_at: row.get(1)? })
            })?
            .collect()
    })
}

/// Takes a player out of a game: their place in the party, their character, and
/// anything they'd sent for the next round. The owner can't be taken out. Returns
/// who was taken out, or None if they weren't in it.
pub fn remove_member(db: &Database, game_id: i64, user_id: i64) -> Result<Option<Member>> {
    db.transaction(|transaction| {
        let Some(member) = transaction
            .query_row(
                "SELECT user_id, role, name, entity_id, joined_at, notify FROM game_members WHERE game_id = ?1 AND user_id = ?2",
                params![game_id, user_id],
                |row| Ok(Member { user_id: row.get(0)?, role: row.get(1)?, name: row.get(2)?, entity_id: row.get(3)?, joined_at: row.get(4)?, notify: row.get(5)? }),
            )
            .optional()?
        else {
            return Ok(None);
        };
        if member.role == OWNER {
            anyhow::bail!("whoever made a game can't be taken out of it");
        }
        transaction.execute("DELETE FROM game_members WHERE game_id = ?1 AND user_id = ?2", params![game_id, user_id])?;
        transaction.execute("DELETE FROM game_actions WHERE game_id = ?1 AND user_id = ?2", params![game_id, user_id.to_string()])?;
        let state_json: String = transaction.query_row("SELECT state_json FROM games WHERE id = ?1", params![game_id], |row| row.get(0))?;
        let mut state: GameState = serde_json::from_str(&state_json)?;
        state.entities.retain(|entity| entity.id != member.entity_id);
        transaction.execute("UPDATE games SET state_json = ?2, updated_at = ?3 WHERE id = ?1", params![game_id, serde_json::to_string(&state)?, now_ms()])?;
        Ok(Some(member))
    })
}

/// Bans a player from a game, so they can't join it again by any way, and turns down
/// any request of theirs still waiting.
pub fn ban(db: &Database, game_id: i64, user_id: i64, by: i64) -> Result<()> {
    db.transaction(|transaction| {
        let now = now_ms();
        transaction.execute(
            "INSERT INTO game_bans (game_id, user_id, banned_at, banned_by) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
            params![game_id, user_id, now, by],
        )?;
        transaction.execute(
            "UPDATE join_requests SET status = ?3, decided_at = ?4 WHERE game_id = ?1 AND user_id = ?2 AND status = ?5",
            params![game_id, user_id, DENIED, now, PENDING],
        )?;
        Ok(())
    })
}

/// Lets a banned player join again. Says whether they were banned.
pub fn unban(db: &Database, game_id: i64, user_id: i64) -> Result<bool> {
    Ok(db.with(|connection| connection.execute("DELETE FROM game_bans WHERE game_id = ?1 AND user_id = ?2", params![game_id, user_id]))? == 1)
}

pub fn is_banned(db: &Database, game_id: i64, user_id: i64) -> Result<bool> {
    db.with(|connection| {
        connection.query_row("SELECT EXISTS (SELECT 1 FROM game_bans WHERE game_id = ?1 AND user_id = ?2)", params![game_id, user_id], |row| row.get(0))
    })
}

/// A player banned from a game, for the admin panel.
#[derive(Debug, Clone, Serialize)]
pub struct BanRow {
    pub user_id: i64,
    pub name: Option<String>,
    pub email: String,
    pub banned_at: i64,
    pub banned_by: Option<String>,
}

pub fn bans(db: &Database, game_id: i64) -> Result<Vec<BanRow>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT users.id, users.display_name, users.email, game_bans.banned_at, COALESCE(admins.display_name, admins.email)
                 FROM game_bans JOIN users ON users.id = game_bans.user_id LEFT JOIN users AS admins ON admins.id = game_bans.banned_by
                 WHERE game_bans.game_id = ?1 ORDER BY game_bans.banned_at DESC",
            )?
            .query_map(params![game_id], |row| Ok(BanRow { user_id: row.get(0)?, name: row.get(1)?, email: row.get(2)?, banned_at: row.get(3)?, banned_by: row.get(4)? }))?
            .collect()
    })
}

/// A game a player is banned from, for their admin screen.
#[derive(Debug, Clone, Serialize)]
pub struct UserBan {
    pub slug: String,
    pub premise: String,
    pub status: String,
    pub banned_at: i64,
    pub banned_by: Option<String>,
}

/// The games a player is banned from, latest ban first.
pub fn user_bans(db: &Database, user_id: i64) -> Result<Vec<UserBan>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT games.slug, games.premise, games.status, game_bans.banned_at, COALESCE(admins.display_name, admins.email)
                 FROM game_bans JOIN games ON games.id = game_bans.game_id LEFT JOIN users AS admins ON admins.id = game_bans.banned_by
                 WHERE game_bans.user_id = ?1 ORDER BY game_bans.banned_at DESC",
            )?
            .query_map(params![user_id], |row| Ok(UserBan { slug: row.get(0)?, premise: row.get(1)?, status: row.get(2)?, banned_at: row.get(3)?, banned_by: row.get(4)? }))?
            .collect()
    })
}

/// What a game's rounds have cost: each round tried, how many tries, and the total.
#[derive(Debug, Clone, Serialize)]
pub struct RoundCost {
    pub round: u32,
    pub tries: i64,
    pub cost_usd: f64,
}

pub fn round_costs(db: &Database, game_id: i64) -> Result<Vec<RoundCost>> {
    db.with(|connection| {
        connection
            .prepare("SELECT round, COUNT(*), SUM(cost_usd) FROM spend WHERE game_id = ?1 GROUP BY round ORDER BY round")?
            .query_map(params![game_id], |row| Ok(RoundCost { round: row.get(0)?, tries: row.get(1)?, cost_usd: row.get(2)? }))?
            .collect()
    })
}

/// When each of a game's rounds was played.
pub fn round_times(db: &Database, game_id: i64) -> Result<Vec<(u32, i64)>> {
    db.with(|connection| {
        connection
            .prepare("SELECT round, created_at FROM game_rounds WHERE game_id = ?1 ORDER BY round")?
            .query_map(params![game_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect()
    })
}

/// When a game began, and how many chat messages, log entries and spectator links it
/// has had: the admin panel's facts about it.
pub fn game_counts(db: &Database, game_id: i64) -> Result<Value> {
    db.with(|connection| {
        let count = |sql: &str| connection.query_row(sql, params![game_id], |row| row.get::<_, i64>(0));
        let created_at: i64 = connection.query_row("SELECT created_at FROM games WHERE id = ?1", params![game_id], |row| row.get(0))?;
        Ok(json!({
            "created_at": created_at,
            "chat_messages": count("SELECT COUNT(*) FROM chat_messages WHERE game_id = ?1")?,
            "log_entries": count("SELECT COUNT(*) FROM game_log WHERE game_id = ?1")?,
            "invites": count("SELECT COUNT(*) FROM invites WHERE game_id = ?1")?,
            "join_requests": count("SELECT COUNT(*) FROM join_requests WHERE game_id = ?1")?,
        }))
    })
}

/// One of a player's games, for the admin panel: their part in it and its cost.
#[derive(Debug, Clone, Serialize)]
pub struct UserGame {
    pub slug: String,
    pub premise: String,
    pub status: String,
    pub round: u32,
    pub role: String,
    pub players: i64,
    pub updated_at: i64,
    pub cost_usd: f64,
}

/// A player's games, latest first.
pub fn user_games(db: &Database, user_id: i64) -> Result<Vec<UserGame>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT games.slug, games.premise, games.status, games.round, game_members.role,
                        (SELECT COUNT(*) FROM game_members AS everyone WHERE everyone.game_id = games.id),
                        games.updated_at,
                        (SELECT COALESCE(SUM(cost_usd), 0) FROM spend WHERE spend.game_id = games.id)
                 FROM game_members JOIN games ON games.id = game_members.game_id
                 WHERE game_members.user_id = ?1 ORDER BY games.updated_at DESC",
            )?
            .query_map(params![user_id], |row| {
                Ok(UserGame {
                    slug: row.get(0)?,
                    premise: row.get(1)?,
                    status: row.get(2)?,
                    round: row.get(3)?,
                    role: row.get(4)?,
                    players: row.get(5)?,
                    updated_at: row.get(6)?,
                    cost_usd: row.get(7)?,
                })
            })?
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_days_in_utc() {
        assert_eq!(day_name(0), "1970-01-01");
        assert_eq!(day_name(951_782_400_000), "2000-02-29");
        assert_eq!(day_name(1_794_355_200_000 + 86_399_999), "2026-11-11");
    }

    fn db_with_users(count: i64) -> Database {
        let db = Database::open_in_memory().unwrap();
        for id in 1..=count {
            db.with(|connection| connection.execute("INSERT INTO users (id, email, created_at) VALUES (?1, ?2, 0)", params![id, format!("u{id}@x.com")])).unwrap();
        }
        db
    }

    #[test]
    fn reads_rolls_old_and_new() {
        let new = r#"{"reason":"Bob sneaks","dice":"1d20","sides":20,"faces":[7],"modifier":0,"total":7}"#;
        let rolls = read_rolls(&format!(r#"["Alice attacks: 1d20+3 → 17", {new}, "unreadable"]"#)).unwrap();
        assert_eq!(rolls.len(), 2, "the unreadable line is left out");
        assert_eq!((rolls[0].reason.as_str(), rolls[0].total, rolls[0].faces.len()), ("Alice attacks", 17, 0));
        assert_eq!((rolls[1].reason.as_str(), rolls[1].faces.as_slice()), ("Bob sneaks", &[7][..]));
    }

    #[test]
    fn a_game_gathers_its_party_then_starts() {
        let db = db_with_users(3);
        let game = create(&db, 1, "Alice", &NewGame { premise: "you found a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        assert_eq!((game.status.as_str(), game.round), (LOBBY, 0));
        assert!(game.slug.starts_with("cave-"), "{}", game.slug);
        let bob = add_member(&db, &game, 2, "Alice").unwrap();
        assert_eq!(bob.entity_id, "alice2", "a second Alice gets her own map ID");
        assert!(pending_actions(&db, game.id).unwrap().is_empty(), "joining a lobby tells the DM nothing");

        assert!(start(&db, &game).unwrap());
        assert!(!start(&db, &game).unwrap(), "only once");
        let game = by_id(&db, game.id).unwrap().unwrap();
        assert_eq!(game.status, ACTIVE);
        assert!(game.state.entity("alice").is_some() && game.state.entity("alice2").is_some());

        // Someone joining once it's going is put on the map, and the DM is told.
        let cy = add_member(&db, &game, 3, "Cy").unwrap();
        let game = by_id(&db, game.id).unwrap().unwrap();
        assert_eq!(game.state.entity(&cy.entity_id).unwrap().player.as_deref(), Some("3"));
        let pending = pending_actions(&db, game.id).unwrap();
        assert_eq!(pending[0].user_id, SYSTEM);
        assert!(pending[0].text.starts_with("Cy joins the party."), "{}", pending[0].text);
        assert_eq!(for_user(&db, 3).unwrap()[0].1, PLAYER);
        assert_eq!(running_counts(&db, 1).unwrap(), (1, 1));
    }

    #[test]
    fn keeps_actions_of_a_round_that_failed() {
        let db = db_with_users(1);
        let game = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        add_action(&db, game.id, &Action::new("1", "first", 1)).unwrap();
        let taken = take_actions(&db, game.id).unwrap();
        add_action(&db, game.id, &Action::new("1", "later", 2)).unwrap();
        restore_actions(&db, game.id, &taken).unwrap();
        let texts: Vec<String> = pending_actions(&db, game.id).unwrap().into_iter().map(|action| action.text).collect();
        assert_eq!(texts, ["first", "later"]);
    }

    #[test]
    fn a_request_is_decided_once() {
        let db = db_with_users(3);
        db.with(|connection| connection.execute("UPDATE users SET display_name = 'Name' || id", [])).unwrap();
        let game = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        let (first, new) = request_to_join(&db, game.id, 2).unwrap();
        let (again, again_new) = request_to_join(&db, game.id, 2).unwrap();
        assert!(new && !again_new);
        assert_eq!((first.id, again.id, again.status.as_str(), again.name.as_str()), (first.id, first.id, PENDING, "Name2"), "one at a time");
        assert_eq!(pending_requests(&db, game.id).unwrap().len(), 1);
        assert!(decide_request(&db, game.id, first.id, false, 1).unwrap());
        assert!(!decide_request(&db, game.id, first.id, true, 3).unwrap(), "the first decision stands");
        let denied = latest_request(&db, game.id, 2).unwrap().unwrap();
        assert_eq!((denied.status.as_str(), denied.decided_by.as_deref()), (DENIED, Some("Name1")));
        assert!(pending_requests(&db, game.id).unwrap().is_empty());
        let (next, _) = request_to_join(&db, game.id, 2).unwrap();
        assert_ne!(next.id, first.id, "a new request after a decision");
    }

    #[test]
    fn email_invites_are_used_once() {
        let db = db_with_users(1);
        let game = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        assert!(invite_email(&db, game.id, "bob@x.com", 1).unwrap());
        assert!(!invite_email(&db, game.id, "bob@x.com", 1).unwrap());
        assert_eq!(email_invited_by(&db, game.id, "bob@x.com").unwrap().as_deref(), Some("Someone"));
        assert!(use_email_invite(&db, game.id, "bob@x.com").unwrap());
        assert!(!use_email_invite(&db, game.id, "bob@x.com").unwrap());
        assert_eq!(email_invited_by(&db, game.id, "bob@x.com").unwrap(), None);
    }

    #[test]
    fn pages_through_chat() {
        let db = db_with_users(1);
        let game = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        let alice = member(&db, game.id, 1).unwrap().unwrap();
        let ids: Vec<i64> = (0..5).map(|n| add_chat(&db, game.id, &alice, &format!("m{n}")).unwrap().id).collect();
        let latest: Vec<String> = chat(&db, game.id, None, 3).unwrap().into_iter().map(|message| message.text).collect();
        assert_eq!(latest, ["m2", "m3", "m4"]);
        let older: Vec<String> = chat(&db, game.id, Some(ids[2]), 3).unwrap().into_iter().map(|message| message.text).collect();
        assert_eq!(older, ["m0", "m1"]);
        assert_eq!(chat(&db, game.id, None, 1).unwrap()[0].name, "Alice");
        assert_eq!(chat_count_since(&db, game.id, 1, 0).unwrap(), 5);
    }

    #[test]
    fn adds_up_spend_by_game_and_owner() {
        let db = db_with_users(2);
        let first = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        let second = create(&db, 1, "Alice", &NewGame { premise: "a mill", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        record_spend(&db, &first, 0.25).unwrap();
        record_spend(&db, &first, 0.5).unwrap();
        record_spend(&db, &second, 1.0).unwrap();
        assert!((game_spend(&db, first.id).unwrap() - 0.75).abs() < 1e-9);
        assert!((owner_spend_since(&db, 1, 0).unwrap() - 1.75).abs() < 1e-9);
        assert_eq!(owner_spend_since(&db, 1, now_ms() + 1).unwrap(), 0.0, "only since the time given");
        assert_eq!(owner_spend_since(&db, 2, 0).unwrap(), 0.0);
    }

    #[test]
    fn cleans_up_what_expired() {
        let db = db_with_users(1);
        let game = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        create_invite(&db, game.id, 1, 1).unwrap();
        let used = create_invite(&db, game.id, 1, 1).unwrap();
        redeem_invite(&db, game.id, &used).unwrap();
        db.with(|connection| {
            connection.execute("INSERT INTO sessions VALUES ('old', 1, 0, 0, 1)", [])?;
            connection.execute("INSERT INTO sessions VALUES ('new', 1, 0, 0, 99999999999999)", [])
        })
        .unwrap();
        assert_eq!(clean_up(&db).unwrap(), 2, "the expired session and the used-up invite");
        assert_eq!(clean_up(&db).unwrap(), 0);
    }

    #[test]
    fn invites_run_out() {
        let db = db_with_users(1);
        let game = create(&db, 1, "Alice", &NewGame { premise: "a cave", tileset: "kenney-tiny", prompt_id: None }).unwrap();
        let token = create_invite(&db, game.id, 1, 2).unwrap();
        assert!(redeem_invite(&db, game.id, &token).unwrap());
        assert!(!redeem_invite(&db, game.id + 1, &token).unwrap(), "only for its own game");
        assert!(redeem_invite(&db, game.id, &token).unwrap());
        assert!(!redeem_invite(&db, game.id, &token).unwrap(), "used up");
        assert!(!redeem_invite(&db, game.id, "nonsense").unwrap());
    }
}

/// An admin's API token, as their list shows it: never the token itself.
#[derive(Debug, Clone, Serialize)]
pub struct ApiToken {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

/// Makes an API token for a user, returning it: the only time it's seen whole.
pub fn create_api_token(db: &Database, user_id: i64, name: &str) -> Result<(ApiToken, String)> {
    let token = format!("dmadm_{}", secret::token());
    let now = now_ms();
    let id = db.with(|connection| {
        connection.execute(
            "INSERT INTO api_tokens (user_id, name, token_hash, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![user_id, name, secret::hash(&token), now],
        )?;
        Ok(connection.last_insert_rowid())
    })?;
    Ok((ApiToken { id, name: name.to_string(), created_at: now, last_used_at: None }, token))
}

/// A user's API tokens that still work, newest first.
pub fn api_tokens(db: &Database, user_id: i64) -> Result<Vec<ApiToken>> {
    db.with(|connection| {
        connection
            .prepare("SELECT id, name, created_at, last_used_at FROM api_tokens WHERE user_id = ?1 AND revoked_at IS NULL ORDER BY id DESC")?
            .query_map(params![user_id], |row| Ok(ApiToken { id: row.get(0)?, name: row.get(1)?, created_at: row.get(2)?, last_used_at: row.get(3)? }))?
            .collect()
    })
}

/// Stops one of a user's API tokens working. False if they have no such token.
pub fn revoke_api_token(db: &Database, user_id: i64, id: i64) -> Result<bool> {
    db.with(|connection| {
        Ok(connection.execute("UPDATE api_tokens SET revoked_at = ?1 WHERE id = ?2 AND user_id = ?3 AND revoked_at IS NULL", params![now_ms(), id, user_id])? > 0)
    })
}

/// Who an API token belongs to, and which token it is.
#[derive(Debug, Clone)]
pub struct TokenOwner {
    pub user_id: i64,
    pub email: String,
    pub display_name: Option<String>,
    pub token_id: i64,
    pub token_name: String,
}

/// The account an API token belongs to, if it works and the account is on. Its use
/// is noted at most once a minute.
pub fn user_for_api_token(db: &Database, token: &str) -> Result<Option<TokenOwner>> {
    let hash = secret::hash(token);
    let now = now_ms();
    db.with(|connection| {
        let found = connection
            .query_row(
                "SELECT users.id, users.email, users.display_name, api_tokens.id, api_tokens.name, api_tokens.last_used_at FROM api_tokens
                 JOIN users ON users.id = api_tokens.user_id
                 WHERE api_tokens.token_hash = ?1 AND api_tokens.revoked_at IS NULL AND users.disabled_at IS NULL",
                params![hash],
                |row| {
                    let owner = TokenOwner { user_id: row.get(0)?, email: row.get(1)?, display_name: row.get(2)?, token_id: row.get(3)?, token_name: row.get(4)? };
                    Ok((owner, row.get::<_, Option<i64>>(5)?))
                },
            )
            .optional()?;
        if let Some((_, last)) = &found
            && last.is_none_or(|last| now - last > 60_000)
        {
            connection.execute("UPDATE api_tokens SET last_used_at = ?1 WHERE token_hash = ?2", params![now, hash])?;
        }
        Ok(found.map(|(owner, _)| owner))
    })
}

/// Ends every session a user has, signing them out everywhere. Returns how many.
pub fn end_sessions(db: &Database, user_id: i64) -> Result<usize> {
    db.with(|connection| connection.execute("DELETE FROM sessions WHERE user_id = ?1", params![user_id]))
}

/// The settings admins have changed, by key, each a JSON value.
pub fn settings(db: &Database) -> Result<Vec<(String, Value)>> {
    db.with(|connection| {
        connection
            .prepare("SELECT key, value FROM settings ORDER BY key")?
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .map(|row| row.map(|(key, value)| (key, serde_json::from_str(&value).unwrap_or(Value::Null))))
            .collect()
    })
}

/// Saves settings an admin changed, and forgets ones set back to the environment's.
pub fn save_settings(db: &Database, admin_id: i64, set: &[(String, Value)], reset: &[String]) -> Result<()> {
    db.transaction(|transaction| {
        let now = now_ms();
        for (key, value) in set {
            transaction.execute(
                "INSERT INTO settings (key, value, updated_at, updated_by) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at, updated_by = excluded.updated_by",
                params![key, value.to_string(), now, admin_id],
            )?;
        }
        for key in reset {
            transaction.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        }
        Ok(())
    })
}

/// Notes something an admin did: `via` says how (the admin page, or which token),
/// `target` what it was done to.
pub fn audit(db: &Database, admin_id: i64, via: &str, action: &str, target: Option<&str>, detail: &Value) -> Result<()> {
    db.with(|connection| {
        connection.execute(
            "INSERT INTO admin_audit (at, admin_id, via, action, target, detail_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![now_ms(), admin_id, via, action, target, detail.to_string()],
        )
    })?;
    Ok(())
}

/// One thing an admin did, as the audit log shows it.
#[derive(Debug, Clone, Serialize)]
pub struct AuditEntry {
    pub id: i64,
    pub at: i64,
    pub admin_id: i64,
    pub admin: String,
    pub via: String,
    pub action: String,
    pub target: Option<String>,
    pub detail: Value,
}

/// What admins did, newest first: at most `limit`, before entry `before` if given.
pub fn audit_log(db: &Database, limit: u32, before: Option<i64>) -> Result<Vec<AuditEntry>> {
    db.with(|connection| {
        connection
            .prepare(
                "SELECT admin_audit.id, admin_audit.at, admin_audit.admin_id, users.email, admin_audit.via, admin_audit.action,
                        admin_audit.target, admin_audit.detail_json
                 FROM admin_audit JOIN users ON users.id = admin_audit.admin_id
                 WHERE ?2 IS NULL OR admin_audit.id < ?2
                 ORDER BY admin_audit.id DESC LIMIT ?1",
            )?
            .query_map(params![limit, before], |row| {
                Ok(AuditEntry {
                    id: row.get(0)?,
                    at: row.get(1)?,
                    admin_id: row.get(2)?,
                    admin: row.get(3)?,
                    via: row.get(4)?,
                    action: row.get(5)?,
                    target: row.get(6)?,
                    detail: serde_json::from_str(&row.get::<_, String>(7)?).unwrap_or(Value::Null),
                })
            })?
            .collect()
    })
}
