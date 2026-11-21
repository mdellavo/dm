//! The settings admins can change while the server runs: the spending limits, the
//! model and its effort, and how many games may run. They start from the
//! environment (`Config`); an admin's changes are kept in the `settings` table and
//! override it, across restarts, until set back.

use std::sync::{Arc, RwLock};

use anyhow::Result;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::config::Config;
use crate::db::Database;
use crate::store;

/// The most games of either kind a setting may allow.
const MAX_GAMES: u64 = 1000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Limits {
    /// The Claude model the DM plays with.
    pub model: String,
    /// A cheaper one for quiet rounds (not the opening, not a fight), or none to
    /// play every round with `model`.
    pub quiet_model: Option<String>,
    /// Its effort, or the model's default.
    pub effort: Option<String>,
    /// Estimated spend, server-wide and for all time, at which every game pauses.
    pub cost_limit_usd: Option<f64>,
    /// What one game may spend.
    pub game_cost_limit_usd: Option<f64>,
    /// What the games one person owns may spend in a day.
    pub user_daily_cost_usd: Option<f64>,
    /// Games that may be under way at once, server-wide.
    pub max_active_games: usize,
    /// Games one person may have under way.
    pub max_games_per_user: usize,
}

/// The settings' names, as the API and the `settings` table know them.
pub const KEYS: &[&str] = &["model", "quiet_model", "effort", "cost_limit_usd", "game_cost_limit_usd", "user_daily_cost_usd", "max_active_games", "max_games_per_user"];

impl Limits {
    fn from_config(config: &Config) -> Self {
        Self {
            model: config.model.clone(),
            quiet_model: None,
            effort: config.effort.clone(),
            cost_limit_usd: config.cost_limit_usd,
            game_cost_limit_usd: config.game_cost_limit_usd,
            user_daily_cost_usd: config.user_daily_cost_usd,
            max_active_games: config.max_active_games,
            max_games_per_user: config.max_games_per_user,
        }
    }

    /// Sets one setting from its JSON value, checking it.
    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "model" => {
                let model = value.as_str().map(str::trim).filter(|model| model.starts_with("claude-") && !model.contains(char::is_whitespace));
                self.model = model.ok_or("model should be a Claude model ID, like claude-opus-5-5.")?.to_string();
            }
            "quiet_model" => {
                self.quiet_model = match value {
                    Value::Null => None,
                    Value::String(model) if model.trim().is_empty() => None,
                    Value::String(model) if model.trim().starts_with("claude-") && !model.trim().contains(char::is_whitespace) => Some(model.trim().to_string()),
                    _ => return Err("quiet_model should be a Claude model ID, like claude-sonnet-5-5, or null to play every round with model.".to_string()),
                };
            }
            "effort" => {
                self.effort = match value {
                    Value::Null => None,
                    Value::String(effort) => dm_claude::effort(Some(effort)).map_err(|err| format!("effort: {err}"))?,
                    _ => return Err("effort should be a string, or null for the model's default.".to_string()),
                };
            }
            "cost_limit_usd" => self.cost_limit_usd = dollars(key, value)?,
            "game_cost_limit_usd" => self.game_cost_limit_usd = dollars(key, value)?,
            "user_daily_cost_usd" => self.user_daily_cost_usd = dollars(key, value)?,
            "max_active_games" => self.max_active_games = games(key, value)?,
            "max_games_per_user" => self.max_games_per_user = games(key, value)?,
            other => return Err(format!("There's no setting called {other}. They are: {}.", KEYS.join(", "))),
        }
        Ok(())
    }
}

/// A dollar amount: null or 0 for no limit.
fn dollars(key: &str, value: &Value) -> Result<Option<f64>, String> {
    match value {
        Value::Null => Ok(None),
        Value::Number(number) => match number.as_f64() {
            Some(amount) if amount.is_finite() && amount >= 0.0 => Ok(Some(amount).filter(|amount| *amount > 0.0)),
            _ => Err(format!("{key} should be a dollar amount of 0 or more.")),
        },
        _ => Err(format!("{key} should be a dollar amount, or null for no limit.")),
    }
}

fn games(key: &str, value: &Value) -> Result<usize, String> {
    value.as_u64().filter(|count| (1..=MAX_GAMES).contains(count)).map(|count| count as usize).ok_or_else(|| format!("{key} should be a whole number from 1 to {MAX_GAMES}."))
}

/// The settings now, shared by everything that reads them.
pub struct Settings {
    db: Arc<Database>,
    /// The environment's, which a setting goes back to when reset.
    defaults: Limits,
    current: RwLock<Limits>,
}

impl Settings {
    /// The environment's settings, with any admins have changed on top. A stored
    /// setting that no longer makes sense is skipped, with a warning.
    pub fn load(config: &Config, db: Arc<Database>) -> Result<Self> {
        let defaults = Limits::from_config(config);
        let mut current = defaults.clone();
        for (key, value) in store::settings(&db)? {
            if let Err(err) = current.set(&key, &value) {
                tracing::warn!(key, %err, "skipped a stored setting");
            }
        }
        Ok(Self { db, defaults, current: RwLock::new(current) })
    }

    pub fn get(&self) -> Limits {
        self.current.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The settings now, the environment's, and which have been changed from it.
    pub fn describe(&self) -> Result<Value> {
        let overridden: Vec<String> = store::settings(&self.db)?.into_iter().map(|(key, _)| key).collect();
        Ok(json!({ "current": self.get(), "defaults": self.defaults, "overridden": overridden }))
    }

    /// Changes settings: each in `set` to its value, and each in `reset` back to the
    /// environment's. All are checked before any is saved. Returns them before and
    /// after.
    pub fn change(&self, admin_id: i64, set: &Map<String, Value>, reset: &[String]) -> Result<(Limits, Limits), String> {
        let mut current = self.current.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        let before = current.clone();
        let mut after = before.clone();
        for key in reset {
            let default = serde_json::to_value(&self.defaults).map_err(|err| err.to_string())?;
            let value = default.get(key).ok_or_else(|| format!("There's no setting called {key}. They are: {}.", KEYS.join(", ")))?;
            after.set(key, value)?;
        }
        for (key, value) in set {
            if reset.contains(key) {
                return Err(format!("{key} can't be both set and reset."));
            }
            after.set(key, value)?;
        }
        let set: Vec<(String, Value)> = set.iter().map(|(key, value)| (key.clone(), value.clone())).collect();
        store::save_settings(&self.db, admin_id, &set, reset).map_err(|err| format!("Couldn't save the settings: {err}"))?;
        *current = after.clone();
        Ok((before, after))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        let mut config = Config::from_env().unwrap();
        config.cost_limit_usd = Some(10.0);
        config.max_active_games = 20;
        config
    }

    #[test]
    fn changes_are_checked_kept_and_reset() {
        let db = Arc::new(Database::open_in_memory().unwrap());
        db.with(|connection| connection.execute("INSERT INTO users (id, email, created_at) VALUES (1, 'admin@x.com', 0)", [])).unwrap();
        let settings = Settings::load(&config(), Arc::clone(&db)).unwrap();
        assert_eq!(settings.get().cost_limit_usd, Some(10.0));

        let set = json!({"cost_limit_usd": 50, "max_active_games": 5, "effort": "high"});
        let (before, after) = settings.change(1, set.as_object().unwrap(), &[]).unwrap();
        assert_eq!((before.cost_limit_usd, after.cost_limit_usd, after.max_active_games), (Some(10.0), Some(50.0), 5));
        // Kept across a restart.
        let again = Settings::load(&config(), Arc::clone(&db)).unwrap();
        assert_eq!((again.get().cost_limit_usd, again.get().effort.as_deref()), (Some(50.0), Some("high")));

        // Nothing is saved if any of it is wrong.
        for bad in [json!({"cost_limit_usd": -1}), json!({"max_active_games": 0}), json!({"model": "gpt-5"}), json!({"effort": "extreme"}), json!({"colour": "red"})] {
            assert!(settings.change(1, bad.as_object().unwrap(), &[]).is_err(), "{bad}");
        }
        assert_eq!(settings.get().max_active_games, 5);

        // Null or 0 is no limit; reset goes back to the environment's.
        settings.change(1, json!({"game_cost_limit_usd": 0}).as_object().unwrap(), &[]).unwrap();
        assert_eq!(settings.get().game_cost_limit_usd, None);
        settings.change(1, &Map::new(), &["cost_limit_usd".to_string(), "max_active_games".to_string()]).unwrap();
        let reset = Settings::load(&config(), db).unwrap();
        assert_eq!((reset.get().cost_limit_usd, reset.get().max_active_games), (Some(10.0), 20));
        assert_eq!(reset.describe().unwrap()["overridden"], json!(["effort", "game_cost_limit_usd"]));
    }
}
