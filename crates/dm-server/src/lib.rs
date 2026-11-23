//! The web app's backend: signing in by email (`auth`) or Google (`google`), games and their rounds (`api`,
//! `store`, `play`), pushing what happens to players (`hub`), and keeping abuse and
//! spend down (`limits`, and the budgets in `play`), and notifications (`push`).

pub mod admin;
pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod google;
pub mod hub;
pub mod limits;
pub mod mail;
pub mod play;
pub mod prompts;
pub mod push;
pub mod recent_log;
pub mod secret;
pub mod settings;
pub mod store;
pub mod web;

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderName, HeaderValue, Method, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use dm_claude::Client;
use dm_claude::usage::UsageTracker;
use serde_json::json;
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::db::Database;
use crate::error::ApiError;
use crate::hub::Hub;
use crate::limits::RateLimiter;
use crate::mail::Mailer;
use crate::play::Tables;
use crate::settings::Settings;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: Arc<Database>,
    pub mailer: Arc<dyn Mailer>,
    pub hub: Arc<Hub>,
    pub tables: Arc<Tables>,
    pub prompts: Arc<Vec<prompts::Prompt>>,
    pub limiter: Arc<RateLimiter>,
    /// Web Push, if the server has a key.
    pub push: Option<Arc<push::Push>>,
    /// When the server started, in ms since the epoch.
    pub started_at: i64,
}

impl AppState {
    /// Everything the server needs, with spend carried over from the last run.
    pub fn new(config: Config, db: Database, mailer: Arc<dyn Mailer>, anthropic: Option<Client>) -> anyhow::Result<Self> {
        let db = Arc::new(db);
        let hub = Arc::new(Hub::new(Arc::clone(&db)));
        // The server-wide limit is checked against `settings`, which admins can change.
        let usage = UsageTracker::resume(store::load_usage(&db)?.unwrap_or_default(), None);
        let settings = Arc::new(Settings::load(&config, Arc::clone(&db))?);
        let push = match &config.vapid_private_key {
            Some(key) => {
                let push = push::Push::new(key, config.push_subject())?;
                Some(Arc::new(if config.push_any_endpoint { push.allowing_any_endpoint() } else { push }))
            }
            None => None,
        };
        let prompts = Arc::new(web::prompts(config.prompts_dir.as_deref())?);
        let tables = Tables::new(Arc::clone(&db), Arc::clone(&hub), anthropic, usage, Arc::clone(&settings), config.round_timeout, push.clone(), Arc::clone(&prompts));
        Ok(Self { config: Arc::new(config), db, mailer, hub, tables, prompts, limiter: Arc::default(), push, started_at: db::now_ms() })
    }
}

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/auth/login", post(auth::login))
        .route("/auth/verify", post(auth::verify))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/methods", get(google::methods))
        .route("/auth/google", get(google::start))
        .route("/auth/google/callback", get(google::callback))
        .route("/me", get(auth::me).patch(auth::update_me))
        .route("/admin", get(admin::overview))
        .route("/admin/games", get(admin::games))
        .route("/admin/settings", get(admin::settings).post(admin::change_settings))
        .route("/admin/status", get(admin::status))
        .route("/admin/errors", get(admin::errors))
        .route("/admin/audit", get(admin::audit_log))
        .route("/admin/users/{id}/sign-out", post(admin::sign_out))
        .route("/admin/tokens", get(admin::tokens).post(admin::create_token))
        .route("/admin/tokens/{id}/revoke", post(admin::revoke_token))
        .route("/admin/users", get(admin::users))
        .route("/admin/users/{id}", get(admin::user))
        .route("/admin/users/{id}/disabled", post(admin::set_disabled))
        .route("/admin/games/{slug}", get(admin::game))
        .route("/admin/games/{slug}/end", post(admin::end_game))
        .route("/admin/games/{slug}/play", post(admin::play_round))
        .route("/admin/games/{slug}/budget", post(admin::set_game_budget))
        .route("/admin/games/{slug}/world", post(admin::fix_world))
        .route("/admin/games/{slug}/rewind", post(admin::rewind))
        .route("/admin/games/{slug}/stats", get(admin::game_stats))
        .route("/admin/outliers", get(admin::outliers))
        .route("/admin/announce", post(admin::announce))
        .route("/admin/users/{id}/budget", post(admin::set_player_budget))
        .route("/admin/games/{slug}/log", get(admin::log))
        .route("/admin/games/{slug}/log.ndjson", get(admin::log_file))
        .route("/admin/games/{slug}/members/{user_id}/remove", post(admin::remove_member))
        .route("/admin/games/{slug}/bans/{user_id}/remove", post(admin::unban))
        .route("/admin/games/{slug}/view", get(admin::view))
        .route("/admin/games/{slug}/view/events", get(admin::view_events))
        .route("/admin/games/{slug}/view/poll", get(admin::view_poll))
        .route("/admin/games/{slug}/view/journal", get(admin::view_journal))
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
        .route("/games/{slug}/journal", get(api::journal))
        .route("/games/{slug}/notify", post(api::set_notify))
        .route("/games/{slug}/watch", post(api::set_watching))
        .route("/watch/{token}", get(api::watch_game))
        .route("/watch/{token}/events", get(api::watch_events))
        .route("/watch/{token}/poll", get(api::watch_poll))
        .route("/watch/{token}/journal", get(api::watch_journal))
        .route("/push/key", get(api::push_key))
        .route("/push/subscriptions", post(api::subscribe))
        .route("/push/unsubscribe", post(api::unsubscribe))
        .fallback(|| async { ApiError::NotFound });
    let app = Router::new()
        .nest("/api", api)
        .route("/health", get(|| async { Json(json!({"ok": true})) }));
    web::serve(app, state.config.web_dir.as_deref())
        .layer(middleware::from_fn_with_state(state.clone(), guard_writes))
        .layer(middleware::from_fn_with_state(state.clone(), security_headers))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Guards every change (anything but GET, HEAD, and OPTIONS):
/// - Refuses changes sent from another site. With SameSite cookies and JSON-only
///   bodies, this is the third guard against cross-site requests. Requests with no
///   Origin, like curl's, aren't from a browser on another site, so they pass.
/// - Limits how many changes one IP can make a minute.
async fn guard_writes(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return next.run(request).await;
    }
    let origin = request.headers().get(header::ORIGIN).and_then(|value| value.to_str().ok());
    if origin.is_some_and(|origin| origin != state.config.public_url) {
        return ApiError::Forbidden("That request came from another site.".to_string()).into_response();
    }
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|ConnectInfo(address)| address.ip());
    let forwarded = request.headers().get("x-forwarded-for").and_then(|value| value.to_str().ok());
    let ip = limits::client_ip(peer, forwarded, state.config.trust_proxy);
    if let Err(refused) = state.limiter.check(limits::WRITES_PER_IP, &ip.to_string()) {
        return refused.into_response();
    }
    next.run(request).await
}

/// What every page and answer carries, to make attacks through the page harder: no
/// scripts, styles, or connections from anywhere else, no framing, and no guessing
/// content types. HSTS once it's served over HTTPS. `blob:` is the page's own data:
/// the 3D map's models carry their textures inside, and three.js reads them that way.
const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
     connect-src 'self' blob:; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

async fn security_headers(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    let mut set = |name: HeaderName, value: &'static str| {
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    };
    set(header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY);
    set(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(header::REFERRER_POLICY, "same-origin");
    set(header::X_FRAME_OPTIONS, "DENY");
    if state.config.https() {
        set(header::STRICT_TRANSPORT_SECURITY, "max-age=31536000");
    }
    response
}
