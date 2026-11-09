//! Settings, from the environment.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct Config {
    pub listen: SocketAddr,
    pub database: PathBuf,
    /// Where players reach the app, for links in emails and the Origin check.
    pub public_url: String,
    pub model: String,
    /// Stops every game once estimated Claude spend reaches it.
    pub cost_limit_usd: Option<f64>,
    /// How long after the first action a round waits for the rest of the party.
    pub round_timeout: Duration,
    pub max_active_games: usize,
    pub max_games_per_user: usize,
    /// The built frontend, served for every path outside /api.
    pub web_dir: PathBuf,
    /// The library of game prompts.
    pub prompts_dir: PathBuf,
    /// Where email goes: `log` (development) or `ses`.
    pub mail: String,
    /// Who email is from, like `Dungeon Master <noreply@example.com>`. Needed for SES.
    pub mail_from: Option<String>,
}

impl Config {
    /// Reads `DM_LISTEN`, `DM_DATABASE`, `DM_PUBLIC_URL`, `DM_MODEL`,
    /// `DM_COST_LIMIT_USD`, `DM_ROUND_TIMEOUT_SECS`, `DM_MAX_ACTIVE_GAMES`,
    /// `DM_MAX_GAMES_PER_USER`, `DM_WEB_DIR`, `DM_PROMPTS_DIR`, `DM_MAIL`, and
    /// `DM_MAIL_FROM`, each with a default fit for development.
    pub fn from_env() -> Result<Self> {
        let var = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
        let listen: SocketAddr = var("DM_LISTEN").unwrap_or_else(|| "127.0.0.1:8080".to_string()).parse().context("DM_LISTEN isn't an address like 127.0.0.1:8080")?;
        let number = |name: &str, default: u64| -> Result<u64> { var(name).map_or(Ok(default), |value| value.parse().with_context(|| format!("{name} isn't a number"))) };
        Ok(Self {
            listen,
            database: PathBuf::from(var("DM_DATABASE").unwrap_or_else(|| "data/dm.db".to_string())),
            public_url: var("DM_PUBLIC_URL").unwrap_or_else(|| format!("http://{listen}")).trim_end_matches('/').to_string(),
            model: var("DM_MODEL").unwrap_or_else(|| dm_claude::DEFAULT_MODEL.to_string()),
            cost_limit_usd: var("DM_COST_LIMIT_USD").map(|value| value.parse().context("DM_COST_LIMIT_USD isn't a number of dollars")).transpose()?,
            round_timeout: Duration::from_secs(number("DM_ROUND_TIMEOUT_SECS", 60)?),
            max_active_games: number("DM_MAX_ACTIVE_GAMES", 20)? as usize,
            max_games_per_user: number("DM_MAX_GAMES_PER_USER", 3)? as usize,
            web_dir: PathBuf::from(var("DM_WEB_DIR").unwrap_or_else(|| "web/dist".to_string())),
            prompts_dir: PathBuf::from(var("DM_PROMPTS_DIR").unwrap_or_else(|| "prompts".to_string())),
            mail: var("DM_MAIL").unwrap_or_else(|| "log".to_string()),
            mail_from: var("DM_MAIL_FROM"),
        })
    }

    /// Whether cookies should be marked Secure.
    pub fn https(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
