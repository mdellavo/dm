//! The admin panel's numbers: users, games, rounds and spend, overall and by day,
//! the latest games with what each cost, and every player with their games. Only people whose email is in the
//! admins file (`DM_ADMINS_FILE`) can see it; to anyone else it doesn't exist.

use std::path::Path as FilePath;

use std::convert::Infallible;

use axum::Json;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::response::sse::{Event as SseEvent, Sse};
use futures_util::Stream;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::User;
use crate::error::{ApiError, ApiResult};
use crate::store;

/// How many days the panel shows, today last.
const DAYS: u32 = 30;
/// How many of the latest games it lists.
const RECENT_GAMES: u32 = 25;

/// Whether an email is in the admins file: one address a line, any case, with
/// blank lines and `#` comments ignored. The file is read each time, so a change to
/// it counts at once. Without a file, or one that can't be read, nobody is.
pub fn is_admin(file: Option<&FilePath>, email: &str) -> bool {
    let Some(file) = file else { return false };
    match std::fs::read_to_string(file) {
        Ok(text) => listed(&text, email),
        Err(err) => {
            tracing::warn!(?err, path = %file.display(), "couldn't read the admins file");
            false
        }
    }
}

fn listed(text: &str, email: &str) -> bool {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .any(|line| !line.is_empty() && line.eq_ignore_ascii_case(email.trim()))
}

/// A signed-in admin, by their session or an API token (`Authorization: Bearer`,
/// for tools like dm-mcp). Anyone else gets a 404, as if there were no panel. The
/// second part says how they came, for the audit log: "page", or which token.
pub struct Admin(pub User, pub String);

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let (user, via) = match bearer(&parts.headers) {
            Some(token) => {
                let owner = store::user_for_api_token(&state.db, token)?.ok_or(ApiError::NotFound)?;
                let via = format!("token {} ({})", owner.token_id, owner.token_name);
                (User { id: owner.user_id, email: owner.email, display_name: owner.display_name }, via)
            }
            None => (User::from_request_parts(parts, state).await?, "page".to_string()),
        };
        if is_admin(state.config.admins_file.as_deref(), &user.email) { Ok(Self(user, via)) } else { Err(ApiError::NotFound) }
    }
}

/// An admin signed in in a browser: API tokens are made and revoked only this way,
/// so a token can't make more of itself.
pub struct AdminSession(pub User);

impl FromRequestParts<AppState> for AdminSession {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if bearer(&parts.headers).is_some() {
            return Err(ApiError::NotFound);
        }
        let Admin(user, _) = Admin::from_request_parts(parts, state).await?;
        Ok(Self(user))
    }
}

/// Notes in the audit log something an admin did. A failure to note it is logged,
/// but doesn't undo what was done.
fn audit(state: &AppState, me: &User, via: &str, action: &str, target: Option<&str>, detail: Value) {
    if let Err(err) = store::audit(&state.db, me.id, via, action, target, &detail) {
        tracing::error!(err = format!("{err:#}"), action, "couldn't write to the audit log");
    }
}

/// The token in an `Authorization: Bearer` header, if there is one.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ").map(str::trim).filter(|token| !token.is_empty())
}

/// How many games `/admin/games` lists at most.
const MAX_GAMES: u32 = 500;
const MAX_TOKEN_NAME_CHARS: usize = 60;

#[derive(Deserialize)]
pub struct GamesQuery {
    status: Option<String>,
    limit: Option<u32>,
}

/// GET /admin/games: the latest games, most recently played first, with what each
/// cost; `status` (lobby, active or over) and `limit` (up to 500) narrow it.
pub async fn games(State(state): State<AppState>, _admin: Admin, Query(query): Query<GamesQuery>) -> ApiResult<Json<Value>> {
    let limit = query.limit.unwrap_or(100).clamp(1, MAX_GAMES);
    let games: Vec<_> = store::recent_games(&state.db, if query.status.is_some() { MAX_GAMES } else { limit })?
        .into_iter()
        .filter(|game| query.status.as_deref().is_none_or(|status| game.status == status))
        .take(limit as usize)
        .collect();
    Ok(Json(json!({ "games": games })))
}

/// GET /admin/tokens: your API tokens.
pub async fn tokens(State(state): State<AppState>, AdminSession(me): AdminSession) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "tokens": store::api_tokens(&state.db, me.id)? })))
}

#[derive(Deserialize)]
pub struct NewToken {
    name: String,
}

/// POST /admin/tokens: makes an API token, shown this once.
pub async fn create_token(State(state): State<AppState>, AdminSession(me): AdminSession, Json(request): Json<NewToken>) -> ApiResult<Json<Value>> {
    let name = request.name.trim();
    if name.is_empty() || name.chars().count() > MAX_TOKEN_NAME_CHARS {
        return Err(ApiError::BadRequest(format!("Give the token a name of up to {MAX_TOKEN_NAME_CHARS} characters.")));
    }
    let (row, token) = store::create_api_token(&state.db, me.id, name)?;
    tracing::info!(admin = me.id, token = row.id, "made an API token");
    audit(&state, &me, "page", "create_token", Some(&format!("token {}", row.id)), json!({"name": name}));
    Ok(Json(json!({ "token": token, "row": row })))
}

/// POST /admin/tokens/{id}/revoke: stops one of your API tokens working.
pub async fn revoke_token(State(state): State<AppState>, AdminSession(me): AdminSession, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    if !store::revoke_api_token(&state.db, me.id, id)? {
        return Err(ApiError::NotFound);
    }
    tracing::info!(admin = me.id, token = id, "revoked an API token");
    audit(&state, &me, "page", "revoke_token", Some(&format!("token {id}")), json!({}));
    Ok(StatusCode::NO_CONTENT)
}

/// Everything the panel shows.
pub async fn overview(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "totals": store::totals(&state.db)?,
        "days": store::days(&state.db, DAYS)?,
        "recent_games": store::recent_games(&state.db, RECENT_GAMES)?,
        "settings": state.tables.settings.get(),
    })))
}

/// GET /admin/users: every player, newest first, with their games and spend.
pub async fn users(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Value>> {
    let file = state.config.admins_file.as_deref();
    let users: Vec<Value> = store::users(&state.db, crate::db::now_ms())?
        .into_iter()
        .map(|user| {
            let admin = is_admin(file, &user.email);
            let mut row = serde_json::to_value(user).unwrap_or_default();
            row["admin"] = json!(admin);
            row
        })
        .collect();
    Ok(Json(json!({ "users": users })))
}

/// GET /admin/users/{id}: everything about one player: their account, sessions,
/// devices, games, and the games they're banned from.
pub async fn user(State(state): State<AppState>, _admin: Admin, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let user = store::user(&state.db, crate::db::now_ms(), id)?.ok_or(ApiError::NotFound)?;
    let admin = is_admin(state.config.admins_file.as_deref(), &user.email);
    let mut row = serde_json::to_value(&user).map_err(anyhow::Error::from)?;
    row["admin"] = json!(admin);
    row["daily_cost_usd"] = json!(store::user_daily_budget(&state.db, id)?);
    row["server_daily_cost_usd"] = json!(state.tables.settings.get().user_daily_cost_usd);
    Ok(Json(json!({
        "user": row,
        "sessions": store::sessions(&state.db, id)?,
        "devices": store::devices(&state.db, id)?,
        "games": store::user_games(&state.db, id)?,
        "banned": store::user_bans(&state.db, id)?,
    })))
}

#[derive(Deserialize)]
pub struct Disabling {
    disabled: bool,
}

/// POST /admin/users/{id}/disabled: turns an account off (signing it out everywhere)
/// or back on. Admins can't turn themselves off.
pub async fn set_disabled(State(state): State<AppState>, Admin(me, via): Admin, Path(id): Path<i64>, Json(request): Json<Disabling>) -> ApiResult<Json<Value>> {
    if id == me.id && request.disabled {
        return Err(ApiError::BadRequest("You can't turn off your own account.".to_string()));
    }
    let user = store::user(&state.db, crate::db::now_ms(), id)?.ok_or(ApiError::NotFound)?;
    store::set_disabled(&state.db, id, request.disabled)?;
    tracing::info!(admin = me.id, user = id, email = %user.email, disabled = request.disabled, "an admin changed an account");
    let action = if request.disabled { "disable_account" } else { "enable_account" };
    audit(&state, &me, &via, action, Some(&format!("user {id}")), json!({"email": user.email}));
    Ok(Json(json!({"disabled": request.disabled})))
}

/// A game by its address, for the admin panel, whoever's in it.
fn game_row(state: &AppState, slug: &str) -> ApiResult<store::GameRow> {
    store::by_slug(&state.db, slug)?.ok_or(ApiError::NotFound)
}

/// GET /admin/games/{slug}: everything about one game: its story, party (with each
/// one's account and character), rounds and what each cost, what's waiting, and the
/// whole world as the DM sees it, its notes included.
pub async fn game(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    let now = crate::db::now_ms();
    let online = state.hub.online(game.id);
    let file = state.config.admins_file.as_deref();
    let members = store::members(&state.db, game.id)?;
    let party: Vec<Value> = members
        .iter()
        .map(|member| {
            let account = store::user(&state.db, now, member.user_id).ok().flatten();
            let character = game.state.entities.iter().find(|entity| entity.id == member.entity_id);
            json!({
                "user_id": member.user_id, "name": member.name, "role": member.role, "joined_at": member.joined_at, "notify": member.notify,
                "online": online.contains(&member.user_id),
                "email": account.as_ref().map(|account| account.email.clone()),
                "admin": account.as_ref().is_some_and(|account| is_admin(file, &account.email)),
                "disabled": account.as_ref().is_some_and(|account| account.disabled_at.is_some()),
                "character": character,
            })
        })
        .collect();
    let prompt = game.prompt_id.as_deref().and_then(|id| state.prompts.iter().find(|prompt| prompt.id == id));
    let costs = store::round_costs(&state.db, game.id)?;
    let times = store::round_times(&state.db, game.id)?;
    let rounds: Vec<Value> = store::rounds(&state.db, game.id)?
        .iter()
        .map(|round| {
            let cost = costs.iter().find(|cost| cost.round == round.round);
            json!({
                "round": round.round, "summary": round.summary, "narration": round.narration,
                "actions": round.actions.len(), "rolls": round.rolls.len(), "effects": round.effects.len(), "speech": round.speech.len(),
                "played_at": times.iter().find(|(number, _)| *number == round.round).map(|(_, at)| *at),
                "tries": cost.map_or(0, |cost| cost.tries), "cost_usd": cost.map_or(0.0, |cost| cost.cost_usd),
            })
        })
        .collect();
    let pending: Vec<Value> = store::pending_actions(&state.db, game.id)?.iter().filter(|action| action.user_id != store::SYSTEM).map(|action| crate::api::pending_view(action, &members)).collect();
    Ok(Json(json!({
        "game": {
            "slug": game.slug, "premise": game.premise, "status": game.status, "round": game.round, "owner_id": game.owner_id,
            "tileset": game.tileset, "tone": crate::prompts::tone_for(&state.prompts, game.prompt_id.as_deref(), &game.premise),
            "prompt": prompt.map(|prompt| json!({"id": prompt.id, "title": prompt.title, "length": prompt.length, "difficulty": prompt.difficulty, "content": prompt.content})),
            "updated_at": game.updated_at,
            "watch_link": store::watch_token(&state.db, game.id)?.is_some(),
            "watching": state.hub.watching(game.id),
            "playing": state.tables.is_playing(game.id), "paused": state.tables.paused(game.id), "plays_at": state.tables.plays_at(game.id, game.round),
            "cost_limit_usd": game.cost_limit_usd,
            "server_cost_limit_usd": state.tables.settings.get().game_cost_limit_usd,
        },
        "stats": store::round_stats(&state.db, game.id)?,
        "counts": store::game_counts(&state.db, game.id)?,
        "cost_usd": costs.iter().map(|cost| cost.cost_usd).sum::<f64>(),
        "tries": costs.iter().map(|cost| cost.tries).sum::<i64>(),
        "party": party,
        "banned": store::bans(&state.db, game.id)?,
        "rounds": rounds,
        "pending": pending,
        "world": {
            "quest": game.state.quest, "notes": game.state.notes, "weather": game.state.weather,
            "width": game.state.width, "height": game.state.height, "props": game.state.props.len(),
            "entities": game.state.entities,
        },
    })))
}

/// POST /admin/games/{slug}/end: ends a game for everyone.
pub async fn end_game(State(state): State<AppState>, Admin(me, via): Admin, Path(slug): Path<String>) -> ApiResult<StatusCode> {
    let game = game_row(&state, &slug)?;
    if store::end(&state.db, game.id)? {
        state.tables.log(&game, "end", json!({"reason": "ended by an admin", "admin": me.id, "rounds": game.round}));
        state.hub.publish(game.id, "game_over", json!({"reason": "The people who run the game ended it."}))?;
        audit(&state, &me, &via, "end_game", Some(&format!("game {slug}")), json!({"round": game.round}));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// POST /admin/games/{slug}/members/{user_id}/remove: takes a player out of a game,
/// with their character, and bans them from it, so they can't join again by an
/// invite or a request until an admin lets them back in. Whoever made it can't be
/// taken out; ending the game does that.
pub async fn remove_member(State(state): State<AppState>, Admin(me, via): Admin, Path((slug, user_id)): Path<(String, i64)>) -> ApiResult<StatusCode> {
    let game = game_row(&state, &slug)?;
    let member = store::members(&state.db, game.id)?.into_iter().find(|member| member.user_id == user_id).ok_or(ApiError::NotFound)?;
    if member.role == store::OWNER {
        return Err(ApiError::BadRequest("Whoever made the game can't be taken out of it. End the game instead.".to_string()));
    }
    store::ban(&state.db, game.id, user_id, me.id)?;
    if store::remove_member(&state.db, game.id, user_id)?.is_some() {
        state.tables.log(&game, "member_removed", json!({"user": user_id, "name": member.name, "admin": me.id, "banned": true}));
        state.hub.publish(game.id, "member_left", json!({"user_id": user_id, "name": member.name}))?;
    }
    audit(&state, &me, &via, "remove_player", Some(&format!("game {slug}")), json!({"user": user_id, "name": member.name, "banned": true}));
    Ok(StatusCode::NO_CONTENT)
}

/// POST /admin/games/{slug}/bans/{user_id}/remove: lets a banned player join the
/// game again (by an invite or a request, like anyone else).
pub async fn unban(State(state): State<AppState>, Admin(me, via): Admin, Path((slug, user_id)): Path<(String, i64)>) -> ApiResult<StatusCode> {
    let game = game_row(&state, &slug)?;
    if !store::unban(&state.db, game.id, user_id)? {
        return Err(ApiError::NotFound);
    }
    state.tables.log(&game, "unbanned", json!({"user": user_id, "admin": me.id}));
    audit(&state, &me, &via, "unban_player", Some(&format!("game {slug}")), json!({"user": user_id}));
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct LogQuery {
    round: Option<u32>,
}

/// GET /admin/games/{slug}/log: the game log, which keeps every round's prompt and
/// every request to Claude and its response, whole, with each tool call. Without
/// `?round=`, what each round holds; with it, that round's entries.
pub async fn log(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>, Query(query): Query<LogQuery>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    Ok(Json(match query.round {
        Some(round) => json!({"round": round, "entries": store::log_entries(&state.db, game.id, Some(round))?}),
        None => json!({"rounds": store::log_rounds(&state.db, game.id)?}),
    }))
}

/// GET /admin/games/{slug}/log.ndjson: the whole game log, as JSON lines to save.
pub async fn log_file(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>) -> ApiResult<Response> {
    let game = game_row(&state, &slug)?;
    let lines = store::log_lines(&state.db, game.id)?;
    let disposition = format!("attachment; filename=\"{}-log.ndjson\"", game.slug);
    Ok(([(header::CONTENT_TYPE, "application/x-ndjson".to_string()), (header::CONTENT_DISPOSITION, disposition)], lines).into_response())
}

/// GET /admin/games/{slug}/view: the game as a spectator sees it, without its
/// spectator link, so admins can watch any game.
pub async fn view(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(crate::api::spectator_view(&state, &game_row(&state, &slug)?)?))
}

/// GET /admin/games/{slug}/view/events: its events as a spectator gets them. An
/// admin watching isn't counted among the spectators the party sees.
pub async fn view_events(
    State(state): State<AppState>,
    _admin: Admin,
    Path(slug): Path<String>,
    Query(query): Query<crate::api::After>,
    headers: HeaderMap,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let game = game_row(&state, &slug)?;
    Ok(crate::api::event_stream(&state, game.id, crate::api::resume_from(&headers, &query), (), crate::api::Audience::Spectator(None)))
}

/// GET /admin/games/{slug}/view/poll: long polling, likewise.
pub async fn view_poll(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>, Query(query): Query<crate::api::After>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    let events = crate::api::wait_for_events(&state, game.id, query.after.unwrap_or(0)).await?;
    let last = events.last().map(|event| event.seq);
    let events: Vec<_> = events.iter().filter(|event| crate::api::for_spectators(event)).collect();
    Ok(Json(json!({"events": events, "last_seq": last, "online": state.hub.online(game.id), "watching": state.hub.watching(game.id)})))
}

#[cfg(test)]
mod tests {
    use super::listed;

    #[test]
    fn reads_the_admins_file() {
        let text = "# who runs the server\nAda@Example.com\n\n  bob@example.com  # ops\n";
        assert!(listed(text, "ada@example.com"));
        assert!(listed(text, "BOB@example.com"));
        assert!(!listed(text, "eve@example.com"));
        assert!(!listed(text, ""), "a blank line isn't an empty address");
        assert!(!listed("# ada@example.com", "ada@example.com"), "comments don't count");
    }
}

#[derive(Deserialize)]
pub struct SettingsChange {
    /// Settings to change, by name, to their new values.
    #[serde(default)]
    set: serde_json::Map<String, Value>,
    /// Settings to set back to the environment's.
    #[serde(default)]
    reset: Vec<String>,
}

/// GET /admin/settings: the settings now (spending limits, the model and effort,
/// how many games may run), the environment's, and which an admin has changed.
pub async fn settings(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Value>> {
    Ok(Json(state.tables.settings.describe()?))
}

/// POST /admin/settings: changes settings, at once and for good (until reset).
/// Checked whole: if any is wrong, none changes.
pub async fn change_settings(State(state): State<AppState>, Admin(me, via): Admin, Json(change): Json<SettingsChange>) -> ApiResult<Json<Value>> {
    if change.set.is_empty() && change.reset.is_empty() {
        return Err(ApiError::BadRequest("Say which settings to set or reset.".to_string()));
    }
    let (before, after) = state.tables.settings.change(me.id, &change.set, &change.reset).map_err(ApiError::BadRequest)?;
    tracing::info!(admin = me.id, ?before, ?after, "an admin changed the settings");
    audit(&state, &me, &via, "change_settings", None, json!({"set": change.set, "reset": change.reset, "before": before, "after": after}));
    // Raising a limit can unpause games; they're retried within a minute anyway.
    Ok(Json(state.tables.settings.describe()?))
}

/// GET /admin/status: how the server is doing: its release and uptime, spend
/// against the limit, rounds being played, games paused and why, rounds waiting on
/// a timer, who's online, rate limits hit, and warnings and errors lately.
pub async fn status(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Value>> {
    let now = crate::db::now_ms();
    let slug = |id: i64| store::by_id(&state.db, id).ok().flatten().map(|game| game.slug).unwrap_or_else(|| format!("game {id}"));
    let crate::play::TableStatus { playing, paused, timers } = state.tables.status();
    let here = state.hub.everyone_here();
    let limits = state.tables.settings.get();
    let spent = state.tables.usage.cost_usd();
    let (warnings, errors) = crate::recent_log::counts(now - 60 * 60 * 1000);
    let release = std::env::current_exe().ok().and_then(|exe| exe.parent().and_then(|dir| dir.file_name()).map(|name| name.to_string_lossy().to_string()));
    let database_bytes = std::fs::metadata(&state.config.database).map(|meta| meta.len()).ok();
    Ok(Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "release": release,
        "started_at": state.started_at,
        "uptime_secs": (now - state.started_at) / 1000,
        "database_bytes": database_bytes,
        "claude": {
            "api_key": state.tables.anthropic.is_some(),
            "model": limits.model,
            "effort": limits.effort,
            "spent_usd": spent,
            "cost_limit_usd": limits.cost_limit_usd,
            "over_cost_limit": limits.cost_limit_usd.is_some_and(|limit| spent >= limit),
            "rate_limited_for_secs": state.tables.rate_limit.remaining().map(|left| left.as_secs()),
        },
        "rounds_playing": playing.into_iter().map(slug).collect::<Vec<_>>(),
        "paused": paused.into_iter().map(|(id, why)| json!({"game": slug(id), "why": why})).collect::<Vec<_>>(),
        "timers": timers.into_iter().map(|(id, round, at)| json!({"game": slug(id), "round": round, "plays_in_secs": ((at - now) / 1000).max(0)})).collect::<Vec<_>>(),
        "online": here.into_iter().map(|(id, players, watching)| json!({"game": slug(id), "players": players, "spectators": watching})).collect::<Vec<_>>(),
        "rate_limits_hit": state.limiter.refusals().into_iter().map(|(name, count)| json!({"limit": name, "times": count})).collect::<Vec<_>>(),
        "last_hour": {"warnings": warnings, "errors": errors},
    })))
}

#[derive(Deserialize)]
pub struct ErrorsQuery {
    /// Only errors, not warnings.
    #[serde(default)]
    errors_only: bool,
    /// Only those from the last this many minutes.
    minutes: Option<i64>,
    limit: Option<usize>,
}

/// GET /admin/errors: the latest warnings and errors the server logged, newest
/// first, from memory (so only since it last started).
pub async fn errors(_admin: Admin, Query(query): Query<ErrorsQuery>) -> ApiResult<Json<Value>> {
    let since = query.minutes.map(|minutes| crate::db::now_ms() - minutes.max(0) * 60_000);
    Ok(Json(json!({ "lines": crate::recent_log::lines(query.errors_only, since, query.limit.unwrap_or(100).clamp(1, 500)) })))
}

#[derive(Deserialize)]
pub struct AuditQuery {
    limit: Option<u32>,
    /// Only entries before this one, for the next page.
    before: Option<i64>,
}

/// GET /admin/audit: what admins have done, newest first.
pub async fn audit_log(State(state): State<AppState>, _admin: Admin, Query(query): Query<AuditQuery>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "entries": store::audit_log(&state.db, query.limit.unwrap_or(50).clamp(1, 500), query.before)? })))
}

/// POST /admin/users/{id}/sign-out: ends every session a player has, so they're
/// signed out everywhere, without turning their account off.
pub async fn sign_out(State(state): State<AppState>, Admin(me, via): Admin, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    let user = store::user(&state.db, crate::db::now_ms(), id)?.ok_or(ApiError::NotFound)?;
    let ended = store::end_sessions(&state.db, id)?;
    tracing::info!(admin = me.id, user = id, ended, "an admin signed a player out everywhere");
    audit(&state, &me, &via, "sign_out_everywhere", Some(&format!("user {id}")), json!({"email": user.email, "sessions": ended}));
    Ok(Json(json!({ "sessions_ended": ended })))
}

/// A dollar amount from a request: null or 0 for none.
fn budget(value: Option<f64>, what: &str) -> ApiResult<Option<f64>> {
    match value {
        None => Ok(None),
        Some(amount) if amount.is_finite() && amount >= 0.0 => Ok(Some(amount).filter(|amount| *amount > 0.0)),
        Some(_) => Err(ApiError::BadRequest(format!("{what} should be a dollar amount of 0 or more, or null for the server's."))),
    }
}

/// POST /admin/games/{slug}/play: plays the game's waiting round now (or retries
/// one that failed or paused), or says why it can't.
pub async fn play_round(State(state): State<AppState>, Admin(me, via): Admin, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    let reason = state.tables.play_now(&game)?;
    if reason.is_none() {
        audit(&state, &me, &via, "play_round", Some(&format!("game {slug}")), json!({"round": game.round}));
    }
    Ok(Json(json!({"started": reason.is_none(), "reason": reason})))
}

#[derive(Deserialize)]
pub struct GameBudget {
    cost_limit_usd: Option<f64>,
}

/// POST /admin/games/{slug}/budget: the game's own budget for the DM, over the
/// server's per-game one; null goes back to the server's. A game paused for its
/// budget plays on once there's room.
pub async fn set_game_budget(State(state): State<AppState>, Admin(me, via): Admin, Path(slug): Path<String>, Json(request): Json<GameBudget>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    let limit = budget(request.cost_limit_usd, "cost_limit_usd")?;
    store::set_game_budget(&state.db, game.id, limit)?;
    audit(&state, &me, &via, "set_game_budget", Some(&format!("game {slug}")), json!({"cost_limit_usd": limit}));
    Ok(Json(json!({"cost_limit_usd": limit, "spent_usd": store::game_spend(&state.db, game.id)?})))
}

#[derive(Deserialize)]
pub struct WorldFix {
    changes: Vec<Value>,
}

/// POST /admin/games/{slug}/world: changes the game's world through the same
/// checked changes the DM makes (`update_state`'s ops), all or none, between
/// rounds. The party's pages get the new world.
pub async fn fix_world(State(state): State<AppState>, Admin(me, via): Admin, Path(slug): Path<String>, Json(request): Json<WorldFix>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    let changes: Vec<dm_engine::state::Change> =
        serde_json::from_value(Value::Array(request.changes.clone())).map_err(|err| ApiError::BadRequest(format!("The changes couldn't be read: {err}")))?;
    let world = state.tables.fix_world(game.id, &changes, me.id).await?.map_err(ApiError::BadRequest)?;
    audit(&state, &me, &via, "fix_world", Some(&format!("game {slug}")), json!({"changes": request.changes}));
    Ok(Json(json!({"world": world})))
}

#[derive(Deserialize)]
pub struct Rewinding {
    round: u32,
}

/// POST /admin/games/{slug}/rewind: undoes the game's rounds from `round` (as the
/// log numbers them, from 0) on, back to the world before it. Waiting actions go
/// too. Rounds played before the world was kept with each can't be undone.
pub async fn rewind(State(state): State<AppState>, Admin(me, via): Admin, Path(slug): Path<String>, Json(request): Json<Rewinding>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    state.tables.rewind(game.id, request.round, me.id).await?.map_err(ApiError::BadRequest)?;
    audit(&state, &me, &via, "rewind", Some(&format!("game {slug}")), json!({"from": game.round, "to": request.round}));
    Ok(Json(json!({"round": request.round})))
}

/// GET /admin/games/{slug}/stats: every attempt at the game's rounds in numbers:
/// cost, tokens, requests, time, refused tool calls and issues found.
pub async fn game_stats(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    Ok(Json(json!({"stats": store::round_stats(&state.db, game.id)?})))
}

#[derive(Deserialize)]
pub struct OutlierQuery {
    days: Option<u32>,
    limit: Option<u32>,
}

/// GET /admin/outliers: across every game in the last `days` (7 by default), the
/// dearest and slowest rounds, those that failed, and those with refused tool
/// calls or issues found, with the totals: the quickest way to a prompt problem.
pub async fn outliers(State(state): State<AppState>, _admin: Admin, Query(query): Query<OutlierQuery>) -> ApiResult<Json<Value>> {
    let days = i64::from(query.days.unwrap_or(7).clamp(1, 365));
    let since = crate::db::now_ms() - days * 24 * 60 * 60 * 1000;
    Ok(Json(store::outliers(&state.db, since, query.limit.unwrap_or(10).clamp(1, 100))?))
}

/// The longest announcement.
const MAX_ANNOUNCEMENT_CHARS: usize = 300;

#[derive(Deserialize)]
pub struct Announcing {
    text: String,
    /// One game, or every one being played.
    slug: Option<String>,
}

/// POST /admin/announce: a notice from the people who run the server, shown at once
/// to everyone with the game open (spectators too): to one game, or to every game
/// being played, for example before maintenance.
pub async fn announce(State(state): State<AppState>, Admin(me, via): Admin, Json(request): Json<Announcing>) -> ApiResult<Json<Value>> {
    let text = request.text.trim();
    if text.is_empty() || text.chars().count() > MAX_ANNOUNCEMENT_CHARS {
        return Err(ApiError::BadRequest(format!("An announcement is 1 to {MAX_ANNOUNCEMENT_CHARS} characters.")));
    }
    let games = match &request.slug {
        Some(slug) => vec![game_row(&state, slug)?],
        None => store::active(&state.db)?,
    };
    let at = crate::db::now_ms();
    for game in &games {
        state.hub.publish(game.id, "announcement", json!({"text": text, "at": at}))?;
    }
    audit(&state, &me, &via, "announce", request.slug.as_ref().map(|slug| format!("game {slug}")).as_deref(), json!({"text": text, "games": games.len()}));
    Ok(Json(json!({"games": games.len()})))
}

#[derive(Deserialize)]
pub struct PlayerBudget {
    daily_cost_usd: Option<f64>,
}

/// POST /admin/users/{id}/budget: what the games one player owns may spend in a
/// day, higher or lower than everyone's; null goes back to the server's.
pub async fn set_player_budget(State(state): State<AppState>, Admin(me, via): Admin, Path(id): Path<i64>, Json(request): Json<PlayerBudget>) -> ApiResult<Json<Value>> {
    let limit = budget(request.daily_cost_usd, "daily_cost_usd")?;
    if !store::set_user_daily_budget(&state.db, id, limit)? {
        return Err(ApiError::NotFound);
    }
    audit(&state, &me, &via, "set_player_budget", Some(&format!("user {id}")), json!({"daily_cost_usd": limit}));
    Ok(Json(json!({"daily_cost_usd": limit})))
}

/// GET /admin/games/{slug}/view/journal: the party's journal, as the party sees it.
pub async fn view_journal(State(state): State<AppState>, _admin: Admin, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    let game = game_row(&state, &slug)?;
    crate::api::journal_for(&state, &game)
}
