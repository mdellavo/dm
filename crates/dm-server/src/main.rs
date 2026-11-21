use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use dm_claude::{Client, Config as ClaudeConfig};
use dm_server::config::Config;
use dm_server::db::Database;
use dm_server::mail::{LogMailer, Mailer, SesMailer};
use dm_server::{AppState, router};
use tracing::{info, warn};

#[tokio::main]
async fn main() -> Result<()> {
    // `dm-server vapid-key` makes a key pair for notifications, and does nothing else.
    if std::env::args().nth(1).as_deref() == Some("vapid-key") {
        let (private, public) = dm_server::push::generate_key();
        println!("DM_VAPID_PRIVATE_KEY={private}\n\nKeep that one secret. The public key, which browsers are given, is:\n{public}");
        return Ok(());
    }
    // Logs go to standard output, and warnings and errors are also kept in memory
    // for the admin API (`recent_log`).
    {
        use tracing_subscriber::layer::SubscriberExt;
        use tracing_subscriber::util::SubscriberInitExt;
        tracing_subscriber::registry()
            .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=warn".into()))
            .with(tracing_subscriber::fmt::layer())
            .with(dm_server::recent_log::RecentLog)
            .init();
    }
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
    if config.google.is_some() {
        info!("signing in with Google is on");
    }
    if config.vapid_private_key.is_some() {
        info!("notifications are on");
    }
    let db = Database::open(&config.database)?;
    let listen = config.listen;
    let mailer: Arc<dyn Mailer> = match config.mail.as_str() {
        "log" => Arc::new(LogMailer),
        "ses" => {
            let from = config.mail_from.clone().context("DM_MAIL=ses needs DM_MAIL_FROM, like 'Dungeon Master <noreply@example.com>'")?;
            info!(%from, "sending email through SES");
            Arc::new(SesMailer::new(from).await)
        }
        other => anyhow::bail!("DM_MAIL is {other}; it should be log or ses"),
    };
    let state = AppState::new(config, db, mailer, anthropic)?;
    state.tables.resume()?;
    state.tables.retry_paused(Duration::from_secs(60));
    tokio::spawn(clean_up_hourly(Arc::clone(&state.db)));

    let listener = tokio::net::TcpListener::bind(listen).await.with_context(|| format!("couldn't listen on {listen}"))?;
    info!(%listen, public_url = %state.config.public_url, "serving");
    let (hub, tables) = (Arc::clone(&state.hub), Arc::clone(&state.tables));
    let rounds = Arc::clone(&state.tables);
    let app = router(state).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            info!("shutting down");
            // No new rounds, and the event streams end so their connections close.
            tables.close();
            hub.shut_down();
        })
        .await?;

    // A round cut off partway would lose its actions, so let any in progress finish.
    if rounds.wait_idle(Duration::from_secs(120)).await {
        info!("stopped");
    } else {
        warn!("stopped with a round still being played; its actions may need sending again");
    }
    Ok(())
}

/// Ctrl-C, or the SIGTERM systemd sends to stop or restart the service.
async fn shutdown_signal() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(err) => {
                warn!(?err, "can't listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

/// Clears out expired sessions, sign-ins, and invites once an hour.
async fn clean_up_hourly(db: Arc<Database>) {
    let mut every = tokio::time::interval(Duration::from_secs(60 * 60));
    loop {
        every.tick().await;
        match dm_server::store::clean_up(&db) {
            Ok(0) => {}
            Ok(removed) => info!(removed, "cleaned up expired sessions, sign-ins, and invites"),
            Err(err) => warn!(err = format!("{err:#}"), "clean-up failed"),
        }
    }
}
