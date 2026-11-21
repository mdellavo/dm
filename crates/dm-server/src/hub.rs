//! What players are sent, and who's here to see it.
//!
//! Every event is stored with a number that counts up within its game, and a
//! broadcast channel per game wakes whoever is waiting. A client that reconnects
//! asks for everything after the last number it saw, so it never misses a round,
//! however long it was away. Presence (who has the game open) isn't stored: it's
//! sent as it changes, and included whenever a game is fetched. Spectators, who
//! watch through a game's link without joining, are counted but not named.
//!
//! A round being played is shown as it's written: its draft (the dice so far and
//! the narration so far) is kept here in memory, not stored, and listeners are
//! woken to read it. The round's stored event replaces it when it's done.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use rusqlite::{Connection, params};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::{broadcast, watch};

use crate::db::{Database, now_ms};

/// How long a long-polling client counts as here after its last request.
const POLL_PRESENCE: Duration = Duration::from_secs(40);

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub seq: i64,
    pub kind: String,
    pub payload: Value,
    pub at: i64,
}

/// What wakes a game's listeners.
#[derive(Debug, Clone)]
pub enum Signal {
    /// An event was stored; read it from the database.
    Stored,
    /// The members who have the game open, or how many spectators are watching,
    /// changed.
    Presence { online: Vec<i64>, watching: usize },
    /// The draft of the round being played changed; read it with `Hub::draft`.
    Draft,
}

#[derive(Default)]
struct Here {
    /// Open event streams, per user.
    streams: HashMap<i64, usize>,
    /// Long-polling users, by when they last asked.
    polled: HashMap<i64, Instant>,
    /// Spectators' open event streams.
    watching: usize,
}

pub struct Hub {
    db: Arc<Database>,
    channels: Mutex<HashMap<i64, broadcast::Sender<Signal>>>,
    here: Mutex<HashMap<i64, Here>>,
    /// Each game's round in progress, as clients receive it.
    drafts: Mutex<HashMap<i64, Value>>,
    /// Turns true when the server is shutting down, so open event streams and long
    /// polls end instead of holding shutdown up.
    closing: watch::Sender<bool>,
}

/// Stores an event in a transaction the caller is writing, so it's saved with what
/// it reports. Call `Hub::notify` once that's committed.
pub fn insert_event(connection: &Connection, game_id: i64, kind: &str, payload: &Value) -> Result<i64> {
    let seq: i64 = connection.query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE game_id = ?1", params![game_id], |row| row.get(0))?;
    connection.execute(
        "INSERT INTO events (game_id, seq, kind, payload_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![game_id, seq, kind, payload.to_string(), now_ms()],
    )?;
    Ok(seq)
}

impl Hub {
    pub fn new(db: Arc<Database>) -> Self {
        Self { db, channels: Mutex::default(), here: Mutex::default(), drafts: Mutex::default(), closing: watch::channel(false).0 }
    }

    /// Ends every event stream and long poll, for shutting down. Clients reconnect to
    /// the next server and pick up where they left off.
    pub fn shut_down(&self) {
        self.closing.send_replace(true);
    }

    /// Resolves when the server starts shutting down.
    pub fn closing(&self) -> watch::Receiver<bool> {
        self.closing.subscribe()
    }

    /// How many event streams a user has open on a game.
    pub fn streams(&self, game_id: i64, user_id: i64) -> usize {
        let here = self.here.lock().expect("presence mutex poisoned");
        here.get(&game_id).and_then(|game| game.streams.get(&user_id)).copied().unwrap_or(0)
    }

    fn sender(&self, game_id: i64) -> broadcast::Sender<Signal> {
        self.channels.lock().expect("channels mutex poisoned").entry(game_id).or_insert_with(|| broadcast::channel(64).0).clone()
    }

    /// Listens for a game's signals. Subscribe before reading what's stored, so
    /// nothing written in between is missed.
    pub fn subscribe(&self, game_id: i64) -> broadcast::Receiver<Signal> {
        self.sender(game_id).subscribe()
    }

    /// Stores an event and tells the game's listeners.
    pub fn publish(&self, game_id: i64, kind: &str, payload: Value) -> Result<i64> {
        let seq = self.db.transaction(|transaction| insert_event(transaction, game_id, kind, &payload))?;
        self.notify(game_id);
        Ok(seq)
    }

    pub fn notify(&self, game_id: i64) {
        // No listeners is fine: there's nobody to tell.
        let _ = self.sender(game_id).send(Signal::Stored);
    }

    /// Keeps the draft of the round being played, and with `tell`, wakes listeners
    /// to read it. A draft not told about goes out with the next one that is.
    pub fn set_draft(&self, game_id: i64, round: u32, rolls: Value, text: &str, tell: bool) {
        let draft = json!({"kind": "narrating", "payload": {"round": round, "rolls": rolls, "text": text}});
        self.drafts.lock().expect("drafts mutex poisoned").insert(game_id, draft);
        if tell {
            let _ = self.sender(game_id).send(Signal::Draft);
        }
    }

    /// The round being played as clients receive it, if one is being written.
    pub fn draft(&self, game_id: i64) -> Option<Value> {
        self.drafts.lock().expect("drafts mutex poisoned").get(&game_id).cloned()
    }

    /// Forgets the draft once the round is played, or has failed.
    pub fn clear_draft(&self, game_id: i64) {
        self.drafts.lock().expect("drafts mutex poisoned").remove(&game_id);
    }

    /// Up to `limit` events after `seq`, oldest first.
    pub fn after(&self, game_id: i64, seq: i64, limit: usize) -> Result<Vec<Event>> {
        let rows = self.db.with(|connection| {
            connection
                .prepare("SELECT seq, kind, payload_json, created_at FROM events WHERE game_id = ?1 AND seq > ?2 ORDER BY seq LIMIT ?3")?
                .query_map(params![game_id, seq, limit as i64], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })?;
        rows.into_iter().map(|(seq, kind, payload, at)| Ok(Event { seq, kind, payload: serde_json::from_str(&payload)?, at })).collect()
    }

    /// The latest event's number, or 0.
    pub fn last_seq(&self, game_id: i64) -> Result<i64> {
        self.db.with(|connection| connection.query_row("SELECT COALESCE(MAX(seq), 0) FROM events WHERE game_id = ?1", params![game_id], |row| row.get(0)))
    }

    /// Marks a user as here for as long as the returned guard lives, like an open
    /// event stream.
    pub fn arrive(self: &Arc<Self>, game_id: i64, user_id: i64) -> Presence {
        let changed = {
            let mut here = self.here.lock().expect("presence mutex poisoned");
            let count = here.entry(game_id).or_default().streams.entry(user_id).or_insert(0);
            *count += 1;
            *count == 1
        };
        if changed {
            self.presence_changed(game_id);
        }
        Presence { hub: Arc::clone(self), game_id, user_id }
    }

    fn leave(&self, game_id: i64, user_id: i64) {
        let changed = {
            let mut here = self.here.lock().expect("presence mutex poisoned");
            let game = here.entry(game_id).or_default();
            match game.streams.get_mut(&user_id) {
                Some(count) if *count > 1 => {
                    *count -= 1;
                    false
                }
                Some(_) => {
                    game.streams.remove(&user_id);
                    true
                }
                None => false,
            }
        };
        if changed {
            self.presence_changed(game_id);
        }
    }

    /// Marks a long-polling user as here for a little while.
    pub fn touch(&self, game_id: i64, user_id: i64) {
        let arrived = {
            let mut here = self.here.lock().expect("presence mutex poisoned");
            let game = here.entry(game_id).or_default();
            let was_here = game.streams.contains_key(&user_id) || game.polled.get(&user_id).is_some_and(|at| at.elapsed() < POLL_PRESENCE);
            game.polled.insert(user_id, Instant::now());
            !was_here
        };
        if arrived {
            self.presence_changed(game_id);
        }
    }

    /// Counts a spectator's event stream as watching for as long as the returned
    /// guard lives, unless `limit` are watching already.
    pub fn watch(self: &Arc<Self>, game_id: i64, limit: usize) -> Option<Watcher> {
        {
            let mut here = self.here.lock().expect("presence mutex poisoned");
            let game = here.entry(game_id).or_default();
            if game.watching >= limit {
                return None;
            }
            game.watching += 1;
        }
        self.presence_changed(game_id);
        Some(Watcher { hub: Arc::clone(self), game_id })
    }

    /// How many spectators have the game open.
    pub fn watching(&self, game_id: i64) -> usize {
        let here = self.here.lock().expect("presence mutex poisoned");
        here.get(&game_id).map_or(0, |game| game.watching)
    }

    /// Who has the game open, in ID order.
    pub fn online(&self, game_id: i64) -> Vec<i64> {
        let here = self.here.lock().expect("presence mutex poisoned");
        let Some(game) = here.get(&game_id) else { return Vec::new() };
        let mut online: Vec<i64> = game
            .streams
            .keys()
            .copied()
            .chain(game.polled.iter().filter(|(_, at)| at.elapsed() < POLL_PRESENCE).map(|(user, _)| *user))
            .collect();
        online.sort_unstable();
        online.dedup();
        online
    }

    /// Every game someone has open: its ID, who's in it, and how many spectators.
    pub fn everyone_here(&self) -> Vec<(i64, Vec<i64>, usize)> {
        let games: Vec<i64> = self.here.lock().expect("presence mutex poisoned").keys().copied().collect();
        let mut here: Vec<_> = games.into_iter().map(|id| (id, self.online(id), self.watching(id))).filter(|(_, online, watching)| !online.is_empty() || *watching > 0).collect();
        here.sort_by_key(|(id, _, _)| *id);
        here
    }

    fn presence_changed(&self, game_id: i64) {
        let _ = self.sender(game_id).send(Signal::Presence { online: self.online(game_id), watching: self.watching(game_id) });
    }
}

/// Keeps a user marked as here until dropped.
pub struct Presence {
    hub: Arc<Hub>,
    game_id: i64,
    user_id: i64,
}

impl Drop for Presence {
    fn drop(&mut self) {
        self.hub.leave(self.game_id, self.user_id);
    }
}

/// Keeps a spectator counted as watching until dropped.
pub struct Watcher {
    hub: Arc<Hub>,
    game_id: i64,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        {
            let mut here = self.hub.here.lock().expect("presence mutex poisoned");
            if let Some(game) = here.get_mut(&self.game_id) {
                game.watching = game.watching.saturating_sub(1);
            }
        }
        self.hub.presence_changed(self.game_id);
    }
}

/// A presence update as clients receive it.
pub fn presence_event(online: &[i64], watching: usize) -> Value {
    json!({"kind": "presence", "payload": {"online": online, "watching": watching}})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hub() -> Arc<Hub> {
        let db = Arc::new(Database::open_in_memory().unwrap());
        db.with(|connection| {
            connection.execute("INSERT INTO users (id, email, created_at) VALUES (1, 'a@x.com', 0)", [])?;
            connection.execute("INSERT INTO games (id, slug, premise, owner_id, status, state_json, created_at, updated_at) VALUES (1, 'g', 'p', 1, 'lobby', '{}', 0, 0)", [])
        })
        .unwrap();
        Arc::new(Hub::new(db))
    }

    #[tokio::test]
    async fn numbers_events_and_wakes_listeners() {
        let hub = hub();
        let mut listener = hub.subscribe(1);
        assert_eq!(hub.publish(1, "one", json!({"n": 1})).unwrap(), 1);
        assert_eq!(hub.publish(1, "two", json!({"n": 2})).unwrap(), 2);
        assert!(matches!(listener.recv().await.unwrap(), Signal::Stored));
        let after: Vec<String> = hub.after(1, 1, 10).unwrap().into_iter().map(|event| event.kind).collect();
        assert_eq!(after, ["two"]);
        assert_eq!(hub.last_seq(1).unwrap(), 2);
    }

    #[tokio::test]
    async fn knows_who_is_here() {
        let hub = hub();
        let mut listener = hub.subscribe(1);
        let first = hub.arrive(1, 7);
        let second = hub.arrive(1, 7);
        assert!(matches!(listener.recv().await.unwrap(), Signal::Presence { online, .. } if online == [7]));
        hub.touch(1, 3);
        assert_eq!(hub.online(1), [3, 7]);
        drop(first);
        assert_eq!(hub.online(1), [3, 7], "still one stream open");
        drop(second);
        assert_eq!(hub.online(1), [3]);
    }

    #[tokio::test]
    async fn counts_spectators_up_to_a_limit() {
        let hub = hub();
        let first = hub.watch(1, 2).unwrap();
        let _second = hub.watch(1, 2).unwrap();
        assert!(hub.watch(1, 2).is_none(), "two is the limit");
        assert_eq!(hub.watching(1), 2);
        assert!(hub.online(1).is_empty(), "spectators aren't players");
        drop(first);
        assert_eq!(hub.watching(1), 1);
        assert!(hub.watch(1, 2).is_some());
    }
}
