//! When rounds are played. A round starts once everyone in the party who has the
//! game open has acted, or a while after the first action, or when someone says go.
//! One round runs at a time per game; one that fails keeps its actions for another
//! try, and the cost limits or a rate limit pause play the same way. A paused game
//! is tried again once its reason has passed (`retry_paused`), opening included.
//! Every attempt's cost is recorded, against the game and against its owner.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;
use dm_claude::Client;
use dm_claude::round::{Dm, Outcome, Progress};
use dm_claude::throttle::Throttle;
use dm_claude::usage::UsageTracker;

use crate::settings::Settings;
use dm_engine::game::Action;
use serde_json::json;
use tracing::{info, warn};

use crate::db::Database;
use crate::hub::Hub;
use crate::push::{Push, Sent};
use crate::secret;
use crate::store::{self, GameRow, Member, PlayedRound};

/// How long a round waits in a fight before it plays without everyone, at most.
const FIGHT_TIMEOUT: Duration = Duration::from_secs(30);
/// As in the Matrix bot: a game ends after this many rounds.
pub const MAX_ROUNDS: u32 = 150;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How often a round's narration goes out as it's written.
const DRAFT_EVERY: Duration = Duration::from_millis(150);

/// What the tables are doing, for the admin API.
pub struct TableStatus {
    /// Games with a round being played.
    pub playing: Vec<i64>,
    /// Games paused, and why.
    pub paused: Vec<(i64, String)>,
    /// Games waiting on a timer: the round, and when it plays (ms since the epoch).
    pub timers: Vec<(i64, u32, i64)>,
}

pub struct Tables {
    pub db: Arc<Database>,
    pub hub: Arc<Hub>,
    pub anthropic: Option<Client>,
    pub usage: UsageTracker,
    pub rate_limit: Throttle,
    /// The model, its effort and the spending limits, which admins can change.
    pub settings: Arc<Settings>,
    pub round_timeout: Duration,
    /// The round a game's timer was set for, so a late timer can't play the next one,
    /// and when it plays it (ms since the epoch), for the page's countdown.
    timers: Mutex<HashMap<i64, (u32, i64)>>,
    locks: Mutex<HashMap<i64, Arc<tokio::sync::Mutex<()>>>>,
    /// Games with a round being played right now.
    playing: Mutex<HashSet<i64>>,
    /// Games whose last try at a round was paused, and why, until one plays.
    paused: Mutex<HashMap<i64, String>>,
    /// Set when the server is shutting down: no new rounds start.
    closing: AtomicBool,
    /// Plays under way, from taking a round's actions to recording it, for shutdown
    /// to wait on.
    in_flight: AtomicUsize,
    /// Notifications on players' devices, if the server has a push key.
    push: Option<Arc<Push>>,
    /// The library, for each game's tone and its DM's guide.
    prompts: Arc<Vec<crate::prompts::Prompt>>,
}

impl Tables {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        db: Arc<Database>,
        hub: Arc<Hub>,
        anthropic: Option<Client>,
        usage: UsageTracker,
        settings: Arc<Settings>,
        round_timeout: Duration,
        push: Option<Arc<Push>>,
        prompts: Arc<Vec<crate::prompts::Prompt>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            db,
            hub,
            anthropic,
            usage,
            rate_limit: Throttle::new(Duration::from_secs(60)),
            settings,
            round_timeout,
            timers: Mutex::default(),
            locks: Mutex::default(),
            playing: Mutex::default(),
            paused: Mutex::default(),
            closing: AtomicBool::new(false),
            in_flight: AtomicUsize::new(0),
            push,
            prompts,
        })
    }

    /// Stops starting rounds, for shutting down. Waiting actions stay in the database,
    /// and `resume` picks them up on the next start.
    pub fn close(&self) {
        self.closing.store(true, Ordering::SeqCst);
    }

    fn closing(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    /// Waits for rounds being played to finish, up to `limit`. True if they did. A
    /// round cut off partway would lose its actions, so shutdown waits for this.
    pub async fn wait_idle(&self, limit: Duration) -> bool {
        let started = Instant::now();
        loop {
            if self.in_flight.load(Ordering::SeqCst) == 0 {
                return true;
            }
            if started.elapsed() >= limit {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// Why the game can't play a round right now, if it can't: no API key, a spending
    /// limit reached, or a rate limit.
    fn pause_reason(&self, game: &GameRow) -> Result<Option<String>> {
        if self.anthropic.is_none() {
            return Ok(Some("The server has no Claude API key, so rounds can't be played.".to_string()));
        }
        let limits = self.settings.get();
        if limits.cost_limit_usd.is_some_and(|limit| self.usage.cost_usd() >= limit) {
            return Ok(Some("The DM has hit the server's spending limit, so the game is paused until it's raised.".to_string()));
        }
        if let Some(limit) = game.cost_limit_usd.or(limits.game_cost_limit_usd)
            && store::game_spend(&self.db, game.id)? >= limit
        {
            return Ok(Some(format!("This game has used its ${limit:.2} budget for the DM, so it's paused.")));
        }
        if let Some(limit) = store::user_daily_budget(&self.db, game.owner_id)?.or(limits.user_daily_cost_usd)
            && store::owner_spend_since(&self.db, game.owner_id, crate::db::now_ms() - DAY_MS)? >= limit
        {
            return Ok(Some(format!(
                "The games this game's owner runs have used their ${limit:.2} DM budget for the last day. Play can go on once some of that is a day old."
            )));
        }
        if self.rate_limit.remaining().is_some() {
            return Ok(Some("The DM is being rate limited. Try again in a minute.".to_string()));
        }
        Ok(None)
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
        if self.closing() {
            return;
        }
        // In a fight, the round comes round sooner, to keep it moving.
        let fighting = store::by_id(&self.db, game_id).ok().flatten().is_some_and(|game| game.state.in_fight());
        let wait = if fighting { self.round_timeout.min(FIGHT_TIMEOUT) } else { self.round_timeout };
        let plays_at = crate::db::now_ms() + wait.as_millis() as i64;
        {
            let mut timers = self.timers.lock().expect("timers mutex poisoned");
            if timers.get(&game_id).is_some_and(|(timed, _)| *timed == round) {
                return;
            }
            timers.insert(game_id, (round, plays_at));
        }
        if let Err(err) = self.hub.publish(game_id, "round_timer", json!({"round": round, "plays_at": plays_at, "fight": fighting})) {
            warn!(err = format!("{err:#}"), game = game_id, "couldn't announce the round's timer");
        }
        let tables = Arc::clone(self);
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let still_waiting = {
                let mut timers = tables.timers.lock().expect("timers mutex poisoned");
                let waiting = timers.get(&game_id).is_some_and(|(timed, _)| *timed == round);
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
        if self.closing() {
            return;
        }
        let tables = Arc::clone(self);
        tokio::spawn(async move { tables.play(game_id, None).await });
    }

    /// Plays the game's next round, if one is waiting. `only_round` is for a timer
    /// set during that round, which shouldn't play a later one.
    async fn play(self: &Arc<Self>, game_id: i64, only_round: Option<u32>) {
        let lock = self.lock_for(game_id);
        let _held = lock.lock().await;
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        if let Err(err) = self.play_locked(game_id, only_round).await {
            warn!(err = format!("{err:#}"), game = game_id, "failed to play a round");
        }
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
    }

    /// The game's lock: held while a round is played, or an admin changes its world,
    /// so the two never cross.
    fn lock_for(&self, game_id: i64) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(self.locks.lock().expect("locks mutex poisoned").entry(game_id).or_default())
    }

    /// For an admin: plays the game's waiting round now (or its opening), or says
    /// why it can't.
    pub fn play_now(self: &Arc<Self>, game: &GameRow) -> Result<Option<String>> {
        if game.status != store::ACTIVE {
            return Ok(Some("The game isn't being played.".to_string()));
        }
        if let Some(reason) = self.pause_reason(game)? {
            return Ok(Some(reason));
        }
        if game.round > 0 && store::pending_actions(&self.db, game.id)?.is_empty() {
            return Ok(Some("Nothing's waiting: nobody has acted this round yet.".to_string()));
        }
        if self.is_playing(game.id) {
            return Ok(Some("A round is being played right now.".to_string()));
        }
        self.play_soon(game.id);
        Ok(None)
    }

    /// For an admin: changes a game's world through the same checked changes the
    /// DM makes, between rounds. The party's pages are sent the new world. Err for
    /// a change that's refused, saying why.
    pub async fn fix_world(&self, game_id: i64, changes: &[dm_engine::state::Change], admin: i64) -> Result<Result<dm_engine::state::GameState, String>> {
        let lock = self.lock_for(game_id);
        let _held = lock.lock().await;
        let Some(game) = store::by_id(&self.db, game_id)? else { return Ok(Err("There's no such game.".to_string())) };
        let mut state = game.state.clone();
        if let Err(err) = state.apply(changes) {
            return Ok(Err(err));
        }
        self.log(&game, "admin_fix", json!({"admin": admin, "changes": serde_json::to_value(changes.iter().map(|change| format!("{change:?}")).collect::<Vec<_>>())?}));
        store::save_state(&self.db, game.id, &state, &json!({"state": state.party_view()}))?;
        self.hub.notify(game.id);
        Ok(Ok(state))
    }

    /// For an admin: undoes the game's rounds from `round` on, back to the world
    /// before it. Err if it can't be, saying why.
    pub async fn rewind(&self, game_id: i64, round: u32, admin: i64) -> Result<Result<(), String>> {
        let lock = self.lock_for(game_id);
        let _held = lock.lock().await;
        let Some(game) = store::by_id(&self.db, game_id)? else { return Ok(Err("There's no such game.".to_string())) };
        if round >= game.round {
            return Ok(Err(format!("The game has played {} rounds, numbered 0 to {}.", game.round, game.round.saturating_sub(1))));
        }
        let Some(state) = store::state_before(&self.db, game.id, round)? else {
            return Ok(Err(format!("The world before round {round} wasn't kept: it was played before the server kept it.")));
        };
        self.timers.lock().expect("timers mutex poisoned").remove(&game.id);
        self.set_paused(game.id, None);
        store::rewind(&self.db, game.id, round, &state, &json!({"round": round}))?;
        store::log(&self.db, game.id, round, "rewound", None, &json!({"admin": admin, "from": game.round, "to": round}))?;
        self.hub.notify(game.id);
        Ok(Ok(()))
    }

    /// Whether a round of the game is being played right now, for a page that opens
    /// partway through one.
    /// What's going on, for the admin API.
    pub fn status(&self) -> TableStatus {
        let mut playing: Vec<i64> = self.playing.lock().expect("playing mutex poisoned").iter().copied().collect();
        let mut paused: Vec<(i64, String)> = self.paused.lock().expect("paused mutex poisoned").iter().map(|(id, why)| (*id, why.clone())).collect();
        let mut timers: Vec<(i64, u32, i64)> = self.timers.lock().expect("timers mutex poisoned").iter().map(|(id, (round, at))| (*id, *round, *at)).collect();
        playing.sort_unstable();
        paused.sort();
        timers.sort_by_key(|timer| timer.2);
        TableStatus { playing, paused, timers }
    }

    pub fn is_playing(&self, game_id: i64) -> bool {
        self.playing.lock().expect("playing mutex poisoned").contains(&game_id)
    }

    /// When the round being waited for plays by itself, if a timer is running for it.
    pub fn plays_at(&self, game_id: i64, round: u32) -> Option<i64> {
        self.timers.lock().expect("timers mutex poisoned").get(&game_id).filter(|(timed, _)| *timed == round).map(|(_, at)| *at)
    }

    /// Why the game's next round is waiting, if its last try was paused, so a page
    /// opened afterwards can say so.
    pub fn paused(&self, game_id: i64) -> Option<String> {
        self.paused.lock().expect("paused mutex poisoned").get(&game_id).cloned()
    }

    fn set_paused(&self, game_id: i64, reason: Option<String>) {
        let mut paused = self.paused.lock().expect("paused mutex poisoned");
        match reason {
            Some(reason) => paused.insert(game_id, reason),
            None => paused.remove(&game_id),
        };
    }

    /// Every `every`, plays the waiting round of each paused game whose reason has
    /// passed: a day's budget freed up as spend ages, or a rate limit run out. Without
    /// this, a paused opening would wait for someone to act.
    pub fn retry_paused(self: &Arc<Self>, every: Duration) {
        let tables = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticks = tokio::time::interval(every);
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            while !tables.closing() {
                ticks.tick().await;
                let games: Vec<i64> = tables.paused.lock().expect("paused mutex poisoned").keys().copied().collect();
                for game_id in games {
                    match tables.ready_again(game_id) {
                        Ok(true) => tables.play_soon(game_id),
                        Ok(false) => {}
                        Err(err) => warn!(err = format!("{err:#}"), game = game_id, "couldn't check a paused game"),
                    }
                }
            }
        });
    }

    /// Whether a paused game can play now. One that's gone or over stops being paused.
    fn ready_again(&self, game_id: i64) -> Result<bool> {
        let game = store::by_id(&self.db, game_id)?.filter(|game| game.status == store::ACTIVE);
        let Some(game) = game else {
            self.set_paused(game_id, None);
            return Ok(false);
        };
        Ok(self.pause_reason(&game)?.is_none())
    }

    async fn play_locked(&self, game_id: i64, only_round: Option<u32>) -> Result<()> {
        if self.closing() {
            return Ok(());
        }
        let Some(game) = store::by_id(&self.db, game_id)? else { return Ok(()) };
        if game.status != store::ACTIVE {
            self.set_paused(game.id, None);
            return Ok(());
        }
        if only_round.is_some_and(|round| round != game.round) {
            return Ok(());
        }
        let actions = store::take_actions(&self.db, game.id)?;
        if actions.is_empty() && game.round > 0 {
            self.set_paused(game.id, None);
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
        let paused = self.pause_reason(&game)?;
        let Some(anthropic) = self.anthropic.as_ref().filter(|_| paused.is_none()) else {
            let reason = paused.unwrap_or_default();
            self.log(&game, "paused", json!({"reason": reason, "actions": actions}));
            store::restore_actions(&self.db, game.id, &actions)?;
            self.set_paused(game.id, Some(reason.clone()));
            self.hub.publish(game.id, "paused", json!({"round": game.round, "reason": reason}))?;
            return Ok(());
        };
        self.set_paused(game.id, None);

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
        let limits = self.settings.get();
        // A quiet round (not the opening, not a fight) can go to a cheaper model,
        // if an admin chose one.
        let quiet = game.round > 0 && !game.state.in_fight();
        let model = limits.quiet_model.as_deref().filter(|_| quiet).unwrap_or(&limits.model).to_string();
        let dm = Dm { anthropic, usage: &self.usage, rate_limit: &self.rate_limit, model: &model, effort: limits.effort.as_deref() };
        let started = Instant::now();
        // The round is shown as it's written: each roll as it's made, and the
        // narration a few times a second.
        let last_told = Mutex::new((None::<Instant>, 0usize));
        let on_progress = |progress: Progress<'_>| {
            let mut last = last_told.lock().expect("draft mutex poisoned");
            let tell = progress.rolls.len() != last.1 || last.0.is_none_or(|at| at.elapsed() >= DRAFT_EVERY);
            if tell {
                *last = (Some(Instant::now()), progress.rolls.len());
            }
            self.hub.set_draft(game.id, game.round, json!(progress.rolls), progress.narration, tell);
        };
        let tone = crate::prompts::tone_for(&self.prompts, game.prompt_id.as_deref(), &game.premise);
        let guide = game.prompt_id.as_deref().and_then(|id| self.prompts.iter().find(|prompt| prompt.id == id)).map(crate::prompts::guide).unwrap_or_default();
        let played = dm.play_live(&game.engine(tone, guide), &players, &rounds, &actions, &on_progress).await;
        self.hub.clear_draft(game.id);
        for (kind, data) in played.log_entries(&model, limits.effort.as_deref()) {
            self.log(&game, kind, data);
        }
        if let Err(err) = store::save_usage(&self.db, &self.usage.snapshot()) {
            warn!(err = format!("{err:#}"), "failed to save usage");
        }
        let cost = played.cost_usd();
        self.log(&game, "cost", json!({"usd": cost}));
        if let Err(err) = store::record_spend(&self.db, &game, cost) {
            warn!(err = format!("{err:#}"), game = game.id, "failed to record spend");
        }

        let mut stat = round_stat(&played, &game, &model, started.elapsed());
        let Outcome { ending, state, rolls } = match played.outcome {
            Ok(outcome) => outcome,
            Err(err) => {
                self.record_stat(game.id, &stat);
                warn!(err = format!("{err:#}"), game = game.id, "the round failed");
                self.log(&game, "round_failed", json!({"error": format!("{err:#}"), "actions": actions}));
                store::restore_actions(&self.db, game.id, &actions)?;
                self.hub.publish(game.id, "round_failed", json!({"round": game.round, "reason": "The DM lost the thread there. Try the round again."}))?;
                return Ok(());
            }
        };

        stat.played = true;
        stat.issues = dm_engine::checks::check_round(&game.state, &state, &ending, game.round == 0);
        if !stat.issues.is_empty() {
            self.log(&game, "issues", json!({"issues": stat.issues}));
        }
        self.record_stat(game.id, &stat);
        self.log(&game, "round", json!({"narration": ending.narration, "summary": ending.summary, "game_over": ending.game_over, "rolls": rolls, "suggestions": ending.suggestions, "effects": ending.effects, "speech": ending.speech, "actions": actions}));
        self.log(&game, "state", serde_json::to_value(&state)?);
        if ending.game_over {
            self.log(&game, "end", json!({"reason": "story ended", "rounds": game.round + 1}));
        }
        // The party is told only what it can see; the log above keeps the whole world.
        // So it sees only what flew between things it can see, or a hidden archer
        // would give themself away.
        let view = state.party_view();
        let seen = |id: &str| view.entities.iter().any(|entity| entity.id == id);
        let effects = ending.effects.into_iter().filter(|effect| seen(&effect.from) && seen(&effect.to)).collect();
        let speech = ending.speech.into_iter().filter(|said| seen(&said.id)).collect();
        let round = PlayedRound { round: game.round, actions, narration: ending.narration, summary: ending.summary, rolls, suggestions: ending.suggestions, effects, speech };
        let event = json!({"round": round, "state": view, "game_over": ending.game_over});
        store::finish_round(&self.db, &game, &round, &state, ending.game_over, &event)?;
        self.hub.notify(game.id);
        self.tell_devices(&game, &round, ending.game_over);
        info!(game = game.id, round = game.round + 1, over = ending.game_over, "played a round");
        Ok(())
    }

    /// Tells the members who asked, on their devices, that a round has been played:
    /// everyone but those with the game open right now, who've seen it already. Sent
    /// in the background; a device whose subscription has gone is forgotten.
    fn tell_devices(&self, game: &GameRow, round: &PlayedRound, over: bool) {
        let Some(push) = &self.push else { return };
        let targets = match store::push_targets(&self.db, game.id) {
            Ok(targets) => targets,
            Err(err) => return warn!(err = format!("{err:#}"), game = game.id, "couldn't look up who to notify"),
        };
        let online = self.hub.online(game.id);
        let message = round_message(game, round, over);
        // Same topic for the whole game: a newer round replaces one not yet delivered.
        let topic = secret::hash(&game.slug)[..32].to_string();
        for (user_id, subscription) in targets.into_iter().filter(|(user_id, _)| !online.contains(user_id)) {
            let (push, db, message, topic, game_id) = (Arc::clone(push), Arc::clone(&self.db), message.clone(), topic.clone(), game.id);
            tokio::spawn(async move {
                match push.send(&subscription, message.as_bytes(), &topic).await {
                    Ok(Sent::Delivered) => {}
                    Ok(Sent::Gone) => {
                        if let Err(err) = store::delete_subscription(&db, &subscription.endpoint, None) {
                            warn!(err = format!("{err:#}"), "couldn't forget a device");
                        }
                    }
                    Err(err) => warn!(err = format!("{err:#}"), game = game_id, user = user_id, "couldn't send a notification"),
                }
            });
        }
    }

    fn record_stat(&self, game_id: i64, stat: &store::RoundStat) {
        if let Err(err) = store::record_round_stat(&self.db, game_id, stat) {
            warn!(err = format!("{err:#}"), game = game_id, "failed to record a round's numbers");
        }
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

/// An attempt at a round in numbers, from what was sent and said: not yet played,
/// and with no issues, which the caller fills in.
fn round_stat(played: &dm_claude::round::Played, game: &GameRow, model: &str, took: Duration) -> store::RoundStat {
    let mut stat = store::RoundStat { round: game.round, model: model.to_string(), cost_usd: played.cost_usd(), ms: took.as_millis() as u64, ..Default::default() };
    for exchange in &played.exchanges {
        stat.requests += 1;
        let Ok(response) = &exchange.response else { continue };
        let usage = &response["usage"];
        let count = |key: &str| usage[key].as_u64().unwrap_or(0);
        stat.input_tokens += count("input_tokens");
        stat.output_tokens += count("output_tokens");
        stat.cache_read_tokens += count("cache_read_input_tokens");
        stat.cache_write_tokens += count("cache_creation_input_tokens");
    }
    stat.refused = played.calls.iter().filter(|call| call["refused"] == true).count() as u32;
    stat
}

/// What a notification says: the game (by its premise), what happened, and the
/// round's first sentence, with where a tap goes.
fn round_message(game: &GameRow, round: &PlayedRound, over: bool) -> String {
    let what = if over {
        "The story has ended.".to_string()
    } else if round.round == 0 {
        "The adventure has begun. Your move.".to_string()
    } else {
        format!("Round {} is in. Your move.", round.round + 1)
    };
    let body = format!("{what}\n{}", first_sentence(&round.narration, 140));
    json!({"title": clip(&game.premise, 60), "body": body.trim_end(), "url": format!("/g/{}", game.slug), "tag": game.slug}).to_string()
}

/// The narration's first sentence, without its Markdown, at most `chars` long.
fn first_sentence(narration: &str, chars: usize) -> String {
    let plain = narration.replace("**", "").replace('_', "");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = plain.char_indices().find(|&(at, c)| matches!(c, '.' | '!' | '?') && plain[at + c.len_utf8()..].starts_with(' ')).map(|(at, c)| at + c.len_utf8());
    clip(&plain[..end.unwrap_or(plain.len())], chars)
}

fn clip(text: &str, chars: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= chars {
        return text.to_string();
    }
    format!("{}…", text.chars().take(chars - 1).collect::<String>().trim_end())
}
