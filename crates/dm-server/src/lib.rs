//! The web app's backend: email sign-in (`auth`), games and their rounds (`api`,
//! `store`, `play`), and pushing what happens to players (`hub`).

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod hub;
pub mod mail;
pub mod play;
pub mod prompts;
pub mod secret;
pub mod store;

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use dm_claude::Client;
use dm_claude::usage::UsageTracker;
use serde_json::json;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::db::Database;
use crate::error::ApiError;
use crate::hub::Hub;
use crate::mail::Mailer;
use crate::play::Tables;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Arc<Database>,
    pub mailer: Arc<dyn Mailer>,
    pub hub: Arc<Hub>,
    pub tables: Arc<Tables>,
    pub prompts: Arc<Vec<prompts::Prompt>>,
}

impl AppState {
    /// Everything the server needs, with spend carried over from the last run.
    pub fn new(config: Config, db: Database, mailer: Arc<dyn Mailer>, anthropic: Option<Client>) -> anyhow::Result<Self> {
        let db = Arc::new(db);
        let hub = Arc::new(Hub::new(Arc::clone(&db)));
        let usage = UsageTracker::resume(store::load_usage(&db)?.unwrap_or_default(), config.cost_limit_usd);
        let tables = Tables::new(Arc::clone(&db), Arc::clone(&hub), anthropic, usage, config.model.clone(), config.round_timeout);
        let prompts = Arc::new(prompts::load(&config.prompts_dir)?);
        Ok(Self { config: Arc::new(config), db, mailer, hub, tables, prompts })
    }
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/verify", post(auth::verify))
        .route("/auth/logout", post(auth::logout))
        .route("/me", get(auth::me).patch(auth::update_me))
        .route("/prompts", get(api::prompts))
        .route("/games", get(api::list_games).post(api::create_game))
        .route("/games/{slug}", get(api::get_game))
        .route("/games/{slug}/start", post(api::start_game))
        .route("/games/{slug}/actions", post(api::act))
        .route("/games/{slug}/go", post(api::go))
        .route("/games/{slug}/end", post(api::end_game))
        .route("/games/{slug}/rounds", get(api::rounds))
        .route("/games/{slug}/log", get(api::game_log))
        .route("/games/{slug}/invites", post(api::invite))
        .route("/games/{slug}/join", post(api::join))
        .route("/games/{slug}/requests", post(api::request_to_join))
        .route("/games/{slug}/requests/{id}", post(api::decide))
        .route("/games/{slug}/email-invites", post(api::invite_by_email))
        .route("/games/{slug}/chat", get(api::chat_history).post(api::send_chat))
        .route("/games/{slug}/events", get(api::events))
        .route("/games/{slug}/poll", get(api::poll))
        .fallback(|| async { ApiError::NotFound });
    // The app's own paths, like /g/some-game, are the page too, which routes them.
    let web = ServeDir::new(&state.config.web_dir).fallback(ServeFile::new(state.config.web_dir.join("index.html")));
    Router::new()
        .nest("/api", api)
        .route("/health", get(|| async { Json(json!({"ok": true})) }))
        .fallback_service(web)
        .layer(middleware::from_fn_with_state(state.clone(), same_origin))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Refuses changes sent from another site. With SameSite cookies and JSON-only
/// bodies this is the third guard against cross-site requests. Requests with no
/// Origin, like curl's, aren't from a browser on another site, so they pass.
async fn same_origin(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let changes = !matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let origin = request.headers().get(header::ORIGIN).and_then(|value| value.to_str().ok());
    if changes && origin.is_some_and(|origin| origin != state.config.public_url) {
        return ApiError::Forbidden("That request came from another site.".to_string()).into_response();
    }
    next.run(request).await
}
