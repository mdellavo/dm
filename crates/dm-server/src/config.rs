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
    /// How hard the DM thinks (`dm_claude::EFFORTS`), or `None` for the model's default.
    pub effort: Option<String>,
    /// Stops every game once estimated Claude spend, server-wide, reaches it.
    pub cost_limit_usd: Option<f64>,
    /// Pauses a game once its own rounds have cost this much.
    pub game_cost_limit_usd: Option<f64>,
    /// Pauses a player's games once the rounds of games they own have cost this much
    /// in the last day.
    pub user_daily_cost_usd: Option<f64>,
    /// How long after the first action a round waits for the rest of the party.
    pub round_timeout: Duration,
    pub max_active_games: usize,
    pub max_games_per_user: usize,
    /// The built frontend, served for every path outside /api. Without one, the copy
    /// built into the binary (with the `embed` feature), or else `web/dist`.
    pub web_dir: Option<PathBuf>,
    /// The library of game prompts. Without one, the copy built into the binary (with
    /// the `embed` feature), or else `prompts`.
    pub prompts_dir: Option<PathBuf>,
    /// Who may see the admin panel: a file of email addresses, one a line.
    pub admins_file: Option<PathBuf>,
    /// Where email goes: `log` (development) or `ses`.
    pub mail: String,
    /// Who email is from, like `Dungeon Master <noreply@example.com>`. Needed for SES.
    pub mail_from: Option<String>,
    /// Whether a proxy on this machine (Caddy) is in front, so the client's address is
    /// the last one in `X-Forwarded-For`.
    pub trust_proxy: bool,
    /// Signing in with Google, if it's set up.
    pub google: Option<GoogleConfig>,
    /// The server's Web Push key (base64url, from `dm-server vapid-key`). Without
    /// one, there are no notifications.
    pub vapid_private_key: Option<String>,
    /// Who push services can contact about this server: an https URL or a mailto.
    /// Without one, the public URL if it's https.
    pub vapid_subject: Option<String>,
    /// Tests only: send notifications to any endpoint, like a local fake push service.
    pub push_any_endpoint: bool,
    /// Where the voice model's files are kept once fetched (`tts.rs`): `DM_TTS_DIR`,
    /// or `tts` beside the database. Without one, the voice model isn't served.
    pub tts_dir: Option<PathBuf>,
}

/// An OAuth client from Google Cloud Console ("Web application"), with
/// `<public_url>/api/auth/google/callback` as an authorized redirect URI.
#[derive(Debug, Clone)]
pub struct GoogleConfig {
    pub client_id: String,
    pub client_secret: String,
    /// Where players are sent to sign in. Changed only by tests.
    pub auth_url: String,
    /// Where sign-in codes are exchanged for ID tokens. Changed only by tests.
    pub token_url: String,
}

impl GoogleConfig {
    pub fn new(client_id: String, client_secret: String) -> Self {
        Self {
            client_id,
            client_secret,
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".to_string(),
            token_url: "https://oauth2.googleapis.com/token".to_string(),
        }
    }
}

impl Config {
    /// Reads `DM_LISTEN`, `DM_DATABASE`, `DM_PUBLIC_URL`, `DM_MODEL`, `DM_EFFORT`,
    /// `DM_COST_LIMIT_USD`, `DM_GAME_COST_LIMIT_USD`, `DM_USER_DAILY_COST_USD`,
    /// `DM_ROUND_TIMEOUT_SECS`, `DM_MAX_ACTIVE_GAMES`, `DM_MAX_GAMES_PER_USER`,
    /// `DM_WEB_DIR`, `DM_PROMPTS_DIR`, `DM_ADMINS_FILE`, `DM_MAIL`, `DM_MAIL_FROM`, `DM_TRUST_PROXY`,
    /// `DM_GOOGLE_CLIENT_ID`, `DM_GOOGLE_CLIENT_SECRET`, `DM_VAPID_PRIVATE_KEY` and
    /// `DM_VAPID_SUBJECT` and `DM_TTS_DIR`, each with a default fit for development.
    pub fn from_env() -> Result<Self> {
        let var = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
        let listen: SocketAddr = var("DM_LISTEN").unwrap_or_else(|| "127.0.0.1:8080".to_string()).parse().context("DM_LISTEN isn't an address like 127.0.0.1:8080")?;
        let number = |name: &str, default: u64| -> Result<u64> { var(name).map_or(Ok(default), |value| value.parse().with_context(|| format!("{name} isn't a number"))) };
        // A dollar amount, where 0 turns the limit off.
        let dollars = |name: &str, default: Option<f64>| -> Result<Option<f64>> {
            let amount = match var(name) {
                Some(value) => Some(value.parse::<f64>().with_context(|| format!("{name} isn't a number of dollars"))?),
                None => default,
            };
            Ok(amount.filter(|amount| *amount > 0.0))
        };
        let google = match (var("DM_GOOGLE_CLIENT_ID"), var("DM_GOOGLE_CLIENT_SECRET")) {
            (Some(id), Some(secret)) => Some(GoogleConfig::new(id, secret)),
            (None, None) => None,
            // Not fatal: the secret may just not be in Parameter Store yet.
            _ => {
                tracing::warn!("Google sign-in needs both DM_GOOGLE_CLIENT_ID and DM_GOOGLE_CLIENT_SECRET, so it's off");
                None
            }
        };
        let database = PathBuf::from(var("DM_DATABASE").unwrap_or_else(|| "data/dm.db".to_string()));
        let tts_dir = var("DM_TTS_DIR").map(PathBuf::from).or_else(|| database.parent().map(|dir| dir.join("tts")));
        Ok(Self {
            listen,
            database,
            public_url: var("DM_PUBLIC_URL").unwrap_or_else(|| format!("http://{listen}")).trim_end_matches('/').to_string(),
            model: var("DM_MODEL").unwrap_or_else(|| dm_claude::DEFAULT_MODEL.to_string()),
            effort: dm_claude::effort(var("DM_EFFORT").as_deref()).context("DM_EFFORT")?,
            cost_limit_usd: dollars("DM_COST_LIMIT_USD", None)?,
            game_cost_limit_usd: dollars("DM_GAME_COST_LIMIT_USD", Some(5.0))?,
            user_daily_cost_usd: dollars("DM_USER_DAILY_COST_USD", Some(2.0))?,
            round_timeout: Duration::from_secs(number("DM_ROUND_TIMEOUT_SECS", 60)?),
            max_active_games: number("DM_MAX_ACTIVE_GAMES", 20)? as usize,
            max_games_per_user: number("DM_MAX_GAMES_PER_USER", 3)? as usize,
            web_dir: var("DM_WEB_DIR").map(PathBuf::from),
            prompts_dir: var("DM_PROMPTS_DIR").map(PathBuf::from),
            admins_file: var("DM_ADMINS_FILE").map(PathBuf::from),
            mail: var("DM_MAIL").unwrap_or_else(|| "log".to_string()),
            mail_from: var("DM_MAIL_FROM"),
            trust_proxy: matches!(var("DM_TRUST_PROXY").as_deref(), Some("1" | "true" | "yes")),
            google,
            vapid_private_key: var("DM_VAPID_PRIVATE_KEY"),
            vapid_subject: var("DM_VAPID_SUBJECT"),
            push_any_endpoint: false,
            tts_dir,
        })
    }

    /// Who push services can contact: DM_VAPID_SUBJECT, the public URL if it's https,
    /// or a placeholder in development.
    pub fn push_subject(&self) -> String {
        self.vapid_subject.clone().unwrap_or_else(|| if self.https() { self.public_url.clone() } else { "mailto:dm@localhost".to_string() })
    }

    /// Whether cookies should be marked Secure.
    pub fn https(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
