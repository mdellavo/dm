//! When rounds are played. A round starts once everyone in the party who has the
//! game open has acted, or a while after the first action, or when someone says go.
//! One round runs at a time per game; one that fails keeps its actions for another
//! try, and the cost limit or a rate limit pauses play the same way.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use dm_claude::Client;
use dm_claude::round::{Dm, Outcome};
use dm_claude::throttle::Throttle;
use dm_claude::usage::UsageTracker;
use dm_engine::game::Action;
use serde_json::json;
use tracing::{info, warn};

use crate::db::Database;
use crate::hub::Hub;
use crate::store::{self, GameRow, Member, PlayedRound};

/// As in the Matrix bot: a game ends after this many rounds.
pub const MAX_ROUNDS: u32 = 150;

pub struct Tables {
    pub db: Arc<Database>,
    pub hub: Arc<Hub>,
    pub anthropic: Option<Client>,
    pub usage: UsageTracker,
    pub rate_limit: Throttle,
    pub model: String,
    pub round_timeout: Duration,
    /// The round a game's timer was set for, so a late timer can't play the next one.
    timers: Mutex<HashMap<i64, u32>>,
    locks: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
    /// Games with a round being played right now.
    playing: Mutex<HashSet<i64>>,
}

impl Tables {
    pub fn new(db: Arc<Database>, hub: Arc<Hub>, anthropic: Option<Client>, usage: UsageTracker, model: String, round_timeout: Duration) -> Arc<Self> {
        Arc::new(Self {
            db,
            hub,
            anthropic,
            usage,
            rate_limit: Throttle::new(Duration::from_secs(60)),
            model,
            round_timeout,
            timers: Mutex::default(),
            locks: Mutex::default(),
            playing: Mutex::default(),
        })
    }

    /// Picks up where the last run left off: openings never played, and rounds with
    /// actions waiting.
    pub fn resume(self: &Arc<Self>) -> Result<()> {
        for game in store::active(&self.db)? {
            if game.round == 0 {
                self.play_soon(game.id);
            } else if !store::pending_actions(&self.db, game.id)?.is_empty() {
                self.start_timer(game.id, game.round);
            }
        }
        Ok(())
    }

    /// After an action: plays now if everyone here has acted, or else makes sure a
    /// timer is running.
    pub fn acted(self: &Arc<Self>, game: &GameRow, members: &[Member], actor: i64) -> Result<()> {
        let acted: Vec<String> = store::pending_actions(&self.db, game.id)?.into_iter().map(|action| action.user_id).collect();
        let mut here = self.hub.online(game.id);
        here.push(actor);
        let waiting = members.iter().filter(|member| here.contains(&member.user_id)).any(|member| !acted.contains(&member.user_id.to_string()));
        if waiting {
            self.start_timer(game.id, game.round);
        } else {
            self.play_soon(game.id);
        }
        Ok(())
    }

    fn start_timer(self: &Arc<Self>, game_id: i64, round: u32) {
        {
            let mut timers = self.timers.lock().expect("timers mutex poisoned");
            if timers.get(&game_id) == Some(&round) {
                return;
            }
            timers.insert(game_id, round);
        }
        let tables = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(tables.round_timeout).await;
            let still_waiting = {
                let mut timers = tables.timers.lock().expect("timers mutex poisoned");
                let waiting = timers.get(&game_id) == Some(&round);
                if waiting {
                    timers.remove(&game_id);
                }
                waiting
            };
            if still_waiting {
                tables.play(game_id, Some(round)).await;
            }
        });
    }

    pub fn play_soon(self: &Arc<Self>, game_id: i64) {
        let tables = Arc::clone(self);
        tokio::spawn(async move { tables.play(game_id, None).await });
    }

    /// Plays the game's next round, if one is waiting. `only_round` is for a timer
    /// set during that round, which shouldn't play a later one.
    async fn play(self: &Arc<Self>, game_id: i64, only_round: Option<u32>) {
        let lock = Arc::clone(self.locks.lock().expect("locks mutex poisoned").entry(game_id).or_default());
        let _held = lock.lock().await;
        if let Err(err) = self.play_locked(game_id, only_round).await {
            warn!(err = format!("{err:#}"), game = game_id, "failed to play a round");
        }
    }

    /// Whether a round of the game is being played right now, for a page that opens
    /// partway through one.
    pub fn is_playing(&self, game_id: i64) -> bool {
        self.playing.lock().expect("playing mutex poisoned").contains(&game_id)
    }

    async fn play_locked(&self, game_id: i64, only_round: Option<u32>) -> Result<()> {
        let Some(game) = store::by_id(&self.db, game_id)? else { return Ok(()) };
        if game.status != store::ACTIVE || only_round.is_some_and(|round| round != game.round) {
            return Ok(());
        }
        let actions = store::take_actions(&self.db, game.id)?;
        if actions.is_empty() && game.round > 0 {
            return Ok(());
        }
        // A new round makes any timer for the last one pointless.
        self.timers.lock().expect("timers mutex poisoned").remove(&game.id);

        if game.round >= MAX_ROUNDS {
            if store::end(&self.db, game.id)? {
                self.log(&game, "end", json!({"reason": "round limit", "rounds": game.round}));
                self.hub.publish(game.id, "game_over", json!({"reason": format!("That's {MAX_ROUNDS} rounds, as long as a game can go.")}))?;
            }
            return Ok(());
        }
        let paused = match &self.anthropic {
            None => Some("The server has no Claude API key, so rounds can't be played."),
            Some(_) if self.usage.over_cost_limit() => Some("The DM has hit the spending limit, so the game is paused until it's raised."),
            Some(_) if self.rate_limit.remaining().is_some() => Some("The DM is being rate limited. Try again in a minute."),
            Some(_) => None,
        };
        let Some(anthropic) = self.anthropic.as_ref().filter(|_| paused.is_none()) else {
            let reason = paused.unwrap_or_default();
            self.log(&game, "paused", json!({"reason": reason, "actions": actions}));
            store::restore_actions(&self.db, game.id, &actions)?;
            self.hub.publish(game.id, "paused", json!({"round": game.round, "reason": reason}))?;
            return Ok(());
        };

        self.playing.lock().expect("playing mutex poisoned").insert(game.id);
        let result = self.play_round(&game, actions, anthropic).await;
        self.playing.lock().expect("playing mutex poisoned").remove(&game.id);
        result
    }

    async fn play_round(&self, game: &GameRow, actions: Vec<Action>, anthropic: &Client) -> Result<()> {
        let game = game.clone();
        self.hub.publish(game.id, "round_started", json!({"round": game.round}))?;
        let members = store::members(&self.db, game.id)?;
        let players: Vec<_> = members.iter().map(Member::player).collect();
        let rounds = store::engine_rounds(&store::rounds(&self.db, game.id)?);
        let dm = Dm { anthropic, usage: &self.usage, rate_limit: &self.rate_limit, model: &self.model };
        let played = dm.play(&game.engine(), &players, &rounds, &actions).await;
        for (kind, data) in played.log_entries(&self.model) {
            self.log(&game, kind, data);
        }
        if let Err(err) = store::save_usage(&self.db, &self.usage.snapshot()) {
            warn!(err = format!("{err:#}"), "failed to save usage");
        }

        let Outcome { ending, state, rolls } = match played.outcome {
            Ok(outcome) => outcome,
            Err(err) => {
                warn!(err = format!("{err:#}"), game = game.id, "the round failed");
                self.log(&game, "round_failed", json!({"error": format!("{err:#}"), "actions": actions}));
                store::restore_actions(&self.db, game.id, &actions)?;
                self.hub.publish(game.id, "round_failed", json!({"round": game.round, "reason": "The DM lost the thread there. Try the round again."}))?;
                return Ok(());
            }
        };

        self.log(&game, "round", json!({"narration": ending.narration, "summary": ending.summary, "game_over": ending.game_over, "rolls": rolls, "actions": actions}));
        self.log(&game, "state", serde_json::to_value(&state)?);
        if ending.game_over {
            self.log(&game, "end", json!({"reason": "story ended", "rounds": game.round + 1}));
        }
        let round = PlayedRound { round: game.round, actions, narration: ending.narration, summary: ending.summary, rolls };
        let event = json!({"round": round, "state": state, "game_over": ending.game_over});
        store::finish_round(&self.db, &game, &round, &state, ending.game_over, &event)?;
        self.hub.notify(game.id);
        info!(game = game.id, round = game.round + 1, over = ending.game_over, "played a round");
        Ok(())
    }

    pub fn log(&self, game: &GameRow, kind: &str, data: serde_json::Value) {
        if let Err(err) = store::log(&self.db, game.id, game.round, kind, None, &data) {
            warn!(err = format!("{err:#}"), game = game.id, kind, "failed to write to the game log");
        }
    }

    /// Notes a player's action in the game log.
    pub fn log_action(&self, game: &GameRow, action: &Action) {
        if let Err(err) = store::log(&self.db, game.id, game.round, "action", Some(&action.user_id), &json!({"text": action.text})) {
            warn!(err = format!("{err:#}"), game = game.id, "failed to write to the game log");
        }
    }
}
