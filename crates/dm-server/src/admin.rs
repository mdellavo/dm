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
/// for tools like dm-mcp). Anyone else gets a 404, as if there were no panel.
pub struct Admin(pub User);

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let user = match bearer(&parts.headers) {
            Some(token) => {
                let (id, email, display_name) = store::user_for_api_token(&state.db, token)?.ok_or(ApiError::NotFound)?;
                User { id, email, display_name }
            }
            None => User::from_request_parts(parts, state).await?,
        };
        if is_admin(state.config.admins_file.as_deref(), &user.email) { Ok(Self(user)) } else { Err(ApiError::NotFound) }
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
        let Admin(user) = Admin::from_request_parts(parts, state).await?;
        Ok(Self(user))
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
    Ok(Json(json!({ "token": token, "row": row })))
}

/// POST /admin/tokens/{id}/revoke: stops one of your API tokens working.
pub async fn revoke_token(State(state): State<AppState>, AdminSession(me): AdminSession, Path(id): Path<i64>) -> ApiResult<StatusCode> {
    if !store::revoke_api_token(&state.db, me.id, id)? {
        return Err(ApiError::NotFound);
    }
    tracing::info!(admin = me.id, token = id, "revoked an API token");
    Ok(StatusCode::NO_CONTENT)
}

/// Everything the panel shows.
pub async fn overview(State(state): State<AppState>, _admin: Admin) -> ApiResult<Json<Value>> {
    let config = &state.config;
    Ok(Json(json!({
        "totals": store::totals(&state.db)?,
        "days": store::days(&state.db, DAYS)?,
        "recent_games": store::recent_games(&state.db, RECENT_GAMES)?,
        "settings": {
            "model": config.model,
            "effort": config.effort,
            "cost_limit_usd": config.cost_limit_usd,
            "game_cost_limit_usd": config.game_cost_limit_usd,
            "user_daily_cost_usd": config.user_daily_cost_usd,
        },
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
pub async fn set_disabled(State(state): State<AppState>, Admin(me): Admin, Path(id): Path<i64>, Json(request): Json<Disabling>) -> ApiResult<Json<Value>> {
    if id == me.id && request.disabled {
        return Err(ApiError::BadRequest("You can't turn off your own account.".to_string()));
    }
    let user = store::user(&state.db, crate::db::now_ms(), id)?.ok_or(ApiError::NotFound)?;
    store::set_disabled(&state.db, id, request.disabled)?;
    tracing::info!(admin = me.id, user = id, email = %user.email, disabled = request.disabled, "an admin changed an account");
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
        },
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
pub async fn end_game(State(state): State<AppState>, Admin(me): Admin, Path(slug): Path<String>) -> ApiResult<StatusCode> {
    let game = game_row(&state, &slug)?;
    if store::end(&state.db, game.id)? {
        state.tables.log(&game, "end", json!({"reason": "ended by an admin", "admin": me.id, "rounds": game.round}));
        state.hub.publish(game.id, "game_over", json!({"reason": "The people who run the game ended it."}))?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// POST /admin/games/{slug}/members/{user_id}/remove: takes a player out of a game,
/// with their character, and bans them from it, so they can't join again by an
/// invite or a request until an admin lets them back in. Whoever made it can't be
/// taken out; ending the game does that.
pub async fn remove_member(State(state): State<AppState>, Admin(me): Admin, Path((slug, user_id)): Path<(String, i64)>) -> ApiResult<StatusCode> {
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
    Ok(StatusCode::NO_CONTENT)
}

/// POST /admin/games/{slug}/bans/{user_id}/remove: lets a banned player join the
/// game again (by an invite or a request, like anyone else).
pub async fn unban(State(state): State<AppState>, Admin(me): Admin, Path((slug, user_id)): Path<(String, i64)>) -> ApiResult<StatusCode> {
    let game = game_row(&state, &slug)?;
    if !store::unban(&state.db, game.id, user_id)? {
        return Err(ApiError::NotFound);
    }
    state.tables.log(&game, "unbanned", json!({"user": user_id, "admin": me.id}));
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
