use std::sync::Arc;

use anyhow::{Context, Result};
use dm_claude::{Client, Config as ClaudeConfig};
use dm_server::config::Config;
use dm_server::db::Database;
use dm_server::mail::LogMailer;
use dm_server::{AppState, router};
use tracing::{info, warn};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=warn".into()))
        .init();
    let config = Config::from_env()?;
    let anthropic = match dm_claude::api_key() {
        Some(key) => {
            let mut claude = ClaudeConfig::new(key)?;
            if let Some(base_url) = dm_claude::base_url() {
                claude = claude.with_base_url(base_url.parse().context("the Claude base URL isn't a URL")?);
            }
            Some(Client::new(claude))
        }
        None => {
            warn!("no DM_ANTHROPIC_API_KEY, so rounds can't be played");
            None
        }
    };
    let db = Database::open(&config.database)?;
    let listen = config.listen;
    let state = AppState::new(config, db, Arc::new(LogMailer), anthropic)?;
    state.tables.resume()?;

    let listener = tokio::net::TcpListener::bind(listen).await.with_context(|| format!("couldn't listen on {listen}"))?;
    info!(%listen, public_url = %state.config.public_url, "serving");
    axum::serve(listener, router(state)).with_graceful_shutdown(async { let _ = tokio::signal::ctrl_c().await; }).await?;
    Ok(())
}
