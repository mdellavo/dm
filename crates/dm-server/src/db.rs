//! The SQLite database: one connection behind a mutex, which is plenty for a game
//! server whose writes are a few per round. Migrations run in order on open, tracked
//! by `PRAGMA user_version`.

use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, Transaction};

/// Each entry moves the schema up one version. Never edit one that has shipped; add
/// another.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE users (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        email TEXT NOT NULL UNIQUE,
        display_name TEXT,
        created_at INTEGER NOT NULL
    );
    -- A sign-in waiting to be finished, by its link or by its code.
    CREATE TABLE login_tokens (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        email TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        code_hash TEXT NOT NULL,
        attempts INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL,
        used_at INTEGER
    );
    CREATE INDEX login_tokens_email ON login_tokens (email, created_at);
    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users (id),
        created_at INTEGER NOT NULL,
        last_seen INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    );
    CREATE INDEX sessions_user ON sessions (user_id);
    -- status is lobby (gathering the party), active, or over.
    CREATE TABLE games (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        slug TEXT NOT NULL UNIQUE,
        premise TEXT NOT NULL,
        owner_id INTEGER NOT NULL REFERENCES users (id),
        status TEXT NOT NULL,
        round INTEGER NOT NULL DEFAULT 0,
        state_json TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );
    CREATE TABLE game_members (
        game_id INTEGER NOT NULL REFERENCES games (id),
        user_id INTEGER NOT NULL REFERENCES users (id),
        role TEXT NOT NULL,
        name TEXT NOT NULL,
        entity_id TEXT NOT NULL,
        joined_at INTEGER NOT NULL,
        PRIMARY KEY (game_id, user_id)
    );
    CREATE INDEX game_members_user ON game_members (user_id);
    CREATE TABLE invites (
        token_hash TEXT PRIMARY KEY,
        game_id INTEGER NOT NULL REFERENCES games (id),
        created_by INTEGER NOT NULL REFERENCES users (id),
        uses_left INTEGER NOT NULL,
        created_at INTEGER NOT NULL,
        expires_at INTEGER NOT NULL
    );
    -- Actions waiting for the next round.
    CREATE TABLE game_actions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id INTEGER NOT NULL REFERENCES games (id),
        user_id TEXT NOT NULL,
        text TEXT NOT NULL,
        sent_at_ms INTEGER NOT NULL
    );
    CREATE INDEX game_actions_game ON game_actions (game_id, id);
    CREATE TABLE game_rounds (
        game_id INTEGER NOT NULL REFERENCES games (id),
        round INTEGER NOT NULL,
        actions_json TEXT NOT NULL,
        narration TEXT NOT NULL,
        summary TEXT NOT NULL,
        rolls_json TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        PRIMARY KEY (game_id, round)
    );
    -- Everything about how each round was played, for working out afterwards how
    -- the DM did and what it cost.
    CREATE TABLE game_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id INTEGER NOT NULL REFERENCES games (id),
        round INTEGER NOT NULL,
        kind TEXT NOT NULL,
        user_id TEXT,
        data_json TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX game_log_game ON game_log (game_id, id);
    -- What players are sent, numbered per game so a reconnecting client can ask for
    -- everything after the last one it saw.
    CREATE TABLE events (
        game_id INTEGER NOT NULL REFERENCES games (id),
        seq INTEGER NOT NULL,
        kind TEXT NOT NULL,
        payload_json TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        PRIMARY KEY (game_id, seq)
    );
    -- Claude spend, so the cost limit holds across restarts.
    CREATE TABLE usage (
        id INTEGER PRIMARY KEY CHECK (id = 1),
        snapshot_json TEXT NOT NULL
    );
", "
    -- Someone with a game's link asking to be let in. status is pending, approved,
    -- or denied; any member decides.
    CREATE TABLE join_requests (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id INTEGER NOT NULL REFERENCES games (id),
        user_id INTEGER NOT NULL REFERENCES users (id),
        status TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        decided_by INTEGER REFERENCES users (id),
        decided_at INTEGER
    );
    CREATE INDEX join_requests_game ON join_requests (game_id, status);
    CREATE UNIQUE INDEX join_requests_one_pending ON join_requests (game_id, user_id) WHERE status = 'pending';
    -- An address a member invited. Whoever signs in with it can join without asking.
    CREATE TABLE email_invites (
        game_id INTEGER NOT NULL REFERENCES games (id),
        email TEXT NOT NULL,
        invited_by INTEGER NOT NULL REFERENCES users (id),
        created_at INTEGER NOT NULL,
        PRIMARY KEY (game_id, email)
    );
", "
    -- The party talking among themselves, out of character. Never sent to the DM.
    CREATE TABLE chat_messages (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id INTEGER NOT NULL REFERENCES games (id),
        user_id INTEGER NOT NULL REFERENCES users (id),
        text TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX chat_messages_game ON chat_messages (game_id, id);
", "
    -- How the game's map is drawn unless a player picks otherwise, and the library
    -- prompt it began from, if any.
    ALTER TABLE games ADD COLUMN tileset TEXT NOT NULL DEFAULT 'kenney-tiny';
    ALTER TABLE games ADD COLUMN prompt_id TEXT;
", "
    -- What each attempt at a round cost, played or not, for per-game and per-owner
    -- budgets.
    CREATE TABLE spend (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id INTEGER NOT NULL REFERENCES games (id),
        owner_id INTEGER NOT NULL REFERENCES users (id),
        round INTEGER NOT NULL,
        cost_usd REAL NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX spend_game ON spend (game_id);
    CREATE INDEX spend_owner ON spend (owner_id, created_at);
", "
    -- Web Push: each device a player has turned notifications on for, as its
    -- browser described it...
    CREATE TABLE push_subscriptions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        user_id INTEGER NOT NULL REFERENCES users (id),
        endpoint TEXT NOT NULL UNIQUE,
        p256dh TEXT NOT NULL,
        auth TEXT NOT NULL,
        created_at INTEGER NOT NULL
    );
    CREATE INDEX push_subscriptions_user ON push_subscriptions (user_id);
    -- ...and whether they want to hear about each game they're in.
    ALTER TABLE game_members ADD COLUMN notify INTEGER NOT NULL DEFAULT 0;
", "
    -- A link for watching the game without joining it, while the party wants one.
    ALTER TABLE games ADD COLUMN watch_token TEXT;
    CREATE UNIQUE INDEX games_watch_token ON games (watch_token);
", "
    -- What the DM suggested the party might do next, offered as commands.
    ALTER TABLE game_rounds ADD COLUMN suggestions_json TEXT NOT NULL DEFAULT '[]';
", "
    -- Missiles and spells the round drew flying across the map.
    ALTER TABLE game_rounds ADD COLUMN effects_json TEXT NOT NULL DEFAULT '[]';
", "
    -- What things on the map said aloud in the round.
    ALTER TABLE game_rounds ADD COLUMN speech_json TEXT NOT NULL DEFAULT '[]';
", "
    -- When an admin turned the account off, if they did: it can't sign in.
    ALTER TABLE users ADD COLUMN disabled_at INTEGER;
", "
    -- Players an admin took out of a game, who can't join it again.
    CREATE TABLE game_bans (
        game_id INTEGER NOT NULL REFERENCES games (id),
        user_id INTEGER NOT NULL REFERENCES users (id),
        banned_at INTEGER NOT NULL,
        banned_by INTEGER NOT NULL REFERENCES users (id),
        PRIMARY KEY (game_id, user_id)
    );
", "
    -- Admins' API tokens, for tools like the dm-mcp server: only their hashes, and
    -- good only for the admin API, and only while their owner is an admin.
    CREATE TABLE api_tokens (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        user_id INTEGER NOT NULL REFERENCES users (id),
        name TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        created_at INTEGER NOT NULL,
        last_used_at INTEGER,
        revoked_at INTEGER
    );
", "
    -- Settings an admin changed while the server ran (spending limits, the model),
    -- each a JSON value, overriding the environment's.
    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL,
        updated_at INTEGER NOT NULL,
        updated_by INTEGER REFERENCES users (id)
    );
    -- What admins did, from the admin page or with an API token.
    CREATE TABLE admin_audit (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at INTEGER NOT NULL,
        admin_id INTEGER NOT NULL REFERENCES users (id),
        via TEXT NOT NULL,
        action TEXT NOT NULL,
        target TEXT,
        detail_json TEXT NOT NULL DEFAULT '{}'
    );
    CREATE INDEX admin_audit_at ON admin_audit (at);
", "
    -- A game's own budget and a player's own daily one, set by an admin over the
    -- server's settings; and the world before each round, so a round can be undone.
    ALTER TABLE games ADD COLUMN cost_limit_usd REAL;
    ALTER TABLE users ADD COLUMN daily_cost_usd REAL;
    ALTER TABLE game_rounds ADD COLUMN state_before_json TEXT;
    -- Each attempt at a round in numbers: what it cost, its tokens and requests, how
    -- long it took, its refused tool calls, and what the checks found
    -- (dm_engine::checks).
    CREATE TABLE round_stats (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        game_id INTEGER NOT NULL REFERENCES games (id),
        round INTEGER NOT NULL,
        played INTEGER NOT NULL,
        model TEXT NOT NULL,
        cost_usd REAL NOT NULL,
        input_tokens INTEGER NOT NULL,
        output_tokens INTEGER NOT NULL,
        cache_read_tokens INTEGER NOT NULL,
        cache_write_tokens INTEGER NOT NULL,
        requests INTEGER NOT NULL,
        ms INTEGER NOT NULL,
        refused INTEGER NOT NULL,
        issues_json TEXT NOT NULL DEFAULT '[]',
        created_at INTEGER NOT NULL
    );
    CREATE INDEX round_stats_game ON round_stats (game_id, round);
    CREATE INDEX round_stats_at ON round_stats (created_at);
"];

#[derive(Debug)]
pub struct Database {
    connection: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
        }
        let connection = Connection::open(path).with_context(|| format!("couldn't open {}", path.display()))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Self::ready(connection)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::ready(Connection::open_in_memory()?)
    }

    fn ready(mut connection: Connection) -> Result<Self> {
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(usize::try_from(version)?) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(migration).with_context(|| format!("migration {} failed", index + 1))?;
            transaction.pragma_update(None, "user_version", i64::try_from(index + 1)?)?;
            transaction.commit()?;
        }
        Ok(Self { connection: Mutex::new(connection) })
    }

    pub fn with<T>(&self, run: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let connection = self.connection.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(run(&connection)?)
    }

    /// Runs `run` in a transaction, committed only if it succeeds.
    pub fn transaction<T>(&self, run: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut connection = self.connection.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let transaction = connection.transaction()?;
        let result = run(&transaction)?;
        transaction.commit()?;
        Ok(result)
    }
}

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_once() {
        let dir = std::env::temp_dir().join(format!("dm-db-test-{}", std::process::id()));
        let path = dir.join("dm.db");
        Database::open(&path).unwrap();
        let reopened = Database::open(&path).unwrap();
        let version: i64 = reopened.with(|connection| connection.pragma_query_value(None, "user_version", |row| row.get(0))).unwrap();
        assert_eq!(usize::try_from(version).unwrap(), MIGRATIONS.len());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
