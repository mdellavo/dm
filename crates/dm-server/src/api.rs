//! The game API. Anyone signed in can see a game's lobby by its link; everything
//! else about a game is for its members.

use std::convert::Infallible;
use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use dm_engine::game::{Action, MAX_ACTION_CHARS};
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;

use crate::AppState;
use crate::auth::User;
use crate::db::now_ms;
use crate::error::{ApiError, ApiResult};
use crate::hub::{Event, Signal, presence_event};
use crate::store::{self, GameRow, Member, PlayedRound};

const MAX_PARTY: usize = 6;
const MAX_PREMISE_CHARS: usize = 1_000;
/// Actions one player can have waiting for a round, so nobody floods the DM.
const MAX_PENDING_PER_PLAYER: usize = 3;
const MAX_INVITE_USES: u32 = 20;
const POLL_WAIT: Duration = Duration::from_secs(25);
const EVENTS_PER_READ: usize = 200;

#[derive(Serialize)]
struct GameSummary {
    slug: String,
    premise: String,
    status: String,
    round: u32,
    role: String,
    quest: String,
    updated_at: i64,
}

pub async fn list_games(State(state): State<AppState>, user: User) -> ApiResult<Json<Value>> {
    let games: Vec<GameSummary> = store::for_user(&state.db, user.id)?
        .into_iter()
        .map(|(game, role)| GameSummary { slug: game.slug, premise: game.premise, status: game.status, round: game.round, role, quest: game.state.quest, updated_at: game.updated_at })
        .collect();
    Ok(Json(json!({ "games": games })))
}

#[derive(Deserialize)]
pub struct NewGame {
    premise: String,
}

pub async fn create_game(State(state): State<AppState>, user: User, Json(new): Json<NewGame>) -> ApiResult<(StatusCode, Json<Value>)> {
    let name = user.name()?;
    let premise = new.premise.trim();
    if premise.is_empty() || premise.chars().count() > MAX_PREMISE_CHARS {
        return Err(ApiError::BadRequest(format!("A premise is 1 to {MAX_PREMISE_CHARS} characters.")));
    }
    let (running, owned) = store::running_counts(&state.db, user.id)?;
    if owned >= state.config.max_games_per_user {
        return Err(ApiError::TooMany(format!("You have {owned} games going. End one before starting another.")));
    }
    if running >= state.config.max_active_games {
        return Err(ApiError::TooMany("There are as many games going as the server can run. Try again later.".to_string()));
    }
    let game = store::create(&state.db, user.id, name, premise)?;
    state.tables.log(&game, "start", json!({"premise": game.premise, "owner": user.id}));
    let view = game_view(&state, &game, &user)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// A game and the caller's place in it: everything for a member, and only the
/// lobby for anyone else.
pub async fn get_game(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    let game = find(&state, &slug)?;
    Ok(Json(game_view(&state, &game, &user)?))
}

fn game_view(state: &AppState, game: &GameRow, user: &User) -> ApiResult<Value> {
    let members = store::members(&state.db, game.id)?;
    let online = state.hub.online(game.id);
    let Some(me) = members.iter().find(|member| member.user_id == user.id) else {
        return Ok(json!({
            "slug": game.slug, "premise": game.premise, "status": game.status, "round": game.round,
            "member": false, "party": members.iter().map(|member| &member.name).collect::<Vec<_>>(),
        }));
    };
    let members_view: Vec<Value> = members
        .iter()
        .map(|member| json!({"user_id": member.user_id, "name": member.name, "role": member.role, "entity_id": member.entity_id, "online": online.contains(&member.user_id)}))
        .collect();
    let pending: Vec<Value> = store::pending_actions(&state.db, game.id)?.iter().filter(|action| action.user_id != store::SYSTEM).map(|action| pending_view(action, &members)).collect();
    Ok(json!({
        "slug": game.slug, "premise": game.premise, "status": game.status, "round": game.round, "owner_id": game.owner_id,
        "member": true, "me": me, "members": members_view, "state": game.state, "pending": pending,
        "rounds": store::rounds(&state.db, game.id)?, "last_seq": state.hub.last_seq(game.id)?,
        "playing": state.tables.is_playing(game.id).then_some(game.round),
    }))
}

fn pending_view(action: &Action, members: &[Member]) -> Value {
    let name = members.iter().find(|member| member.user_id.to_string() == action.user_id).map(|member| member.name.as_str());
    json!({"user_id": action.user_id.parse::<i64>().ok(), "name": name, "text": action.text})
}

fn find(state: &AppState, slug: &str) -> ApiResult<GameRow> {
    store::by_slug(&state.db, slug)?.ok_or(ApiError::NotFound)
}

/// The game and the caller's membership, or 404 for anyone not in it. Not 403: a
/// non-member learns nothing more than the lobby already shows.
fn as_member(state: &AppState, slug: &str, user: &User) -> ApiResult<(GameRow, Member, Vec<Member>)> {
    let game = find(state, slug)?;
    let members = store::members(&state.db, game.id)?;
    let me = members.iter().find(|member| member.user_id == user.id).cloned().ok_or(ApiError::NotFound)?;
    Ok((game, me, members))
}

pub async fn start_game(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<StatusCode> {
    let (game, me, members) = as_member(&state, &slug, &user)?;
    if me.role != store::OWNER {
        return Err(ApiError::Forbidden("Only whoever made the game can start it.".to_string()));
    }
    if !store::start(&state.db, &game)? {
        return Err(ApiError::Conflict("The game has already started.".to_string()));
    }
    state.tables.log(&game, "started", json!({"party": members}));
    state.hub.publish(game.id, "game_started", json!({"party": members.iter().map(|member| &member.name).collect::<Vec<_>>()}))?;
    state.tables.play_soon(game.id);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct NewAction {
    text: String,
}

pub async fn act(State(state): State<AppState>, user: User, Path(slug): Path<String>, Json(new): Json<NewAction>) -> ApiResult<StatusCode> {
    let (game, me, members) = as_member(&state, &slug, &user)?;
    if game.status != store::ACTIVE {
        return Err(ApiError::Conflict(if game.status == store::LOBBY { "The game hasn't started yet." } else { "This game is over." }.to_string()));
    }
    let text = new.text.trim();
    if text.is_empty() {
        return Err(ApiError::BadRequest("Say what your character does.".to_string()));
    }
    if text.chars().count() > MAX_ACTION_CHARS {
        return Err(ApiError::BadRequest(format!("An action is at most {MAX_ACTION_CHARS} characters.")));
    }
    let user_id = me.user_id.to_string();
    let mine = store::pending_actions(&state.db, game.id)?.iter().filter(|action| action.user_id == user_id).count();
    if mine >= MAX_PENDING_PER_PLAYER {
        return Err(ApiError::TooMany(format!("You've said {mine} things this round already. Wait for the DM.")));
    }
    let action = Action::new(user_id, text, now_ms());
    store::add_action(&state.db, game.id, &action)?;
    state.tables.log_action(&game, &action);
    state.hub.publish(game.id, "action", json!({"round": game.round, "action": pending_view(&action, &members)}))?;
    state.tables.acted(&game, &members, me.user_id)?;
    Ok(StatusCode::ACCEPTED)
}

/// Plays the round now, without waiting for everyone.
pub async fn go(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<StatusCode> {
    let (game, _, _) = as_member(&state, &slug, &user)?;
    if game.status != store::ACTIVE {
        return Err(ApiError::Conflict("The game isn't being played.".to_string()));
    }
    if store::pending_actions(&state.db, game.id)?.is_empty() && game.round > 0 {
        return Err(ApiError::Conflict("Nobody has acted yet this round.".to_string()));
    }
    state.tables.play_soon(game.id);
    Ok(StatusCode::ACCEPTED)
}

pub async fn end_game(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<StatusCode> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    if me.role != store::OWNER {
        return Err(ApiError::Forbidden("Only whoever made the game can end it.".to_string()));
    }
    if store::end(&state.db, game.id)? {
        state.tables.log(&game, "end", json!({"reason": "ended by its owner", "rounds": game.round}));
        state.hub.publish(game.id, "game_over", json!({"reason": "Whoever started the game ended it."}))?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn rounds(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<Json<Vec<PlayedRound>>> {
    let (game, _, _) = as_member(&state, &slug, &user)?;
    Ok(Json(store::rounds(&state.db, game.id)?))
}

/// The game log as JSON lines, for the owner to work out how the DM played.
pub async fn game_log(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<Response> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    if me.role != store::OWNER {
        return Err(ApiError::Forbidden("Only whoever made the game can read its log.".to_string()));
    }
    Ok(([(header::CONTENT_TYPE, "application/x-ndjson")], store::log_lines(&state.db, game.id)?).into_response())
}

#[derive(Deserialize, Default)]
pub struct NewInvite {
    uses: Option<u32>,
}

pub async fn invite(State(state): State<AppState>, user: User, Path(slug): Path<String>, body: Option<Json<NewInvite>>) -> ApiResult<(StatusCode, Json<Value>)> {
    let (game, _, _) = as_member(&state, &slug, &user)?;
    if game.status == store::OVER {
        return Err(ApiError::Conflict("This game is over.".to_string()));
    }
    let uses = body.map(|Json(body)| body).unwrap_or_default().uses.unwrap_or(5).clamp(1, MAX_INVITE_USES);
    let token = store::create_invite(&state.db, game.id, user.id, uses)?;
    let url = format!("{}/g/{}?invite={token}", state.config.public_url, game.slug);
    Ok((StatusCode::CREATED, Json(json!({"token": token, "url": url, "uses": uses}))))
}

#[derive(Deserialize)]
pub struct Join {
    invite: String,
}

pub async fn join(State(state): State<AppState>, user: User, Path(slug): Path<String>, Json(join): Json<Join>) -> ApiResult<Json<Value>> {
    let name = user.name()?.to_string();
    let game = find(&state, &slug)?;
    let members = store::members(&state.db, game.id)?;
    if members.iter().any(|member| member.user_id == user.id) {
        return Ok(Json(game_view(&state, &game, &user)?));
    }
    if game.status == store::OVER {
        return Err(ApiError::Conflict("This game is over.".to_string()));
    }
    if members.len() >= MAX_PARTY {
        return Err(ApiError::Conflict(format!("The party is full at {MAX_PARTY}.")));
    }
    if !store::redeem_invite(&state.db, game.id, &join.invite)? {
        return Err(ApiError::Forbidden("That invite isn't good any more. Ask the party for a new one.".to_string()));
    }
    let member = store::add_member(&state.db, &game, user.id, &name)?;
    state.tables.log(&game, "joined", json!({"user_id": user.id, "name": name, "entity_id": member.entity_id}));
    let game = find(&state, &slug)?;
    let entity = game.state.entity(&member.entity_id).cloned();
    state.hub.publish(game.id, "member_joined", json!({"member": member, "entity": entity}))?;
    Ok(Json(game_view(&state, &game, &user)?))
}

#[derive(Deserialize)]
pub struct After {
    after: Option<i64>,
}

/// Server-sent events: everything stored after `Last-Event-ID` (or `?after=`), then
/// each event as it happens, with presence changes in between.
pub async fn events(
    State(state): State<AppState>,
    user: User,
    Path(slug): Path<String>,
    Query(query): Query<After>,
    headers: HeaderMap,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    let resume_from = headers.get("last-event-id").and_then(|value| value.to_str().ok()).and_then(|value| value.parse().ok());
    let mut last = resume_from.or(query.after).unwrap_or(0);
    let mut signals = state.hub.subscribe(game.id);
    let presence = state.hub.arrive(game.id, me.user_id);
    let hub = state.hub.clone();

    let stream = async_stream::stream! {
        let _presence = presence;
        yield Ok(SseEvent::default().data(presence_event(&hub.online(game.id)).to_string()));
        loop {
            match hub.after(game.id, last, EVENTS_PER_READ) {
                Ok(events) => {
                    let full = events.len() == EVENTS_PER_READ;
                    for event in events {
                        last = event.seq;
                        yield Ok(sse_event(&event));
                    }
                    if full {
                        continue;
                    }
                }
                Err(err) => {
                    tracing::warn!(err = format!("{err:#}"), "failed to read events");
                    break;
                }
            }
            loop {
                match signals.recv().await {
                    Ok(Signal::Stored) | Err(RecvError::Lagged(_)) => break,
                    Ok(Signal::Presence(online)) => yield Ok(SseEvent::default().data(presence_event(&online).to_string())),
                    Err(RecvError::Closed) => return,
                }
            }
        }
    };
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20))))
}

fn sse_event(event: &Event) -> SseEvent {
    SseEvent::default().id(event.seq.to_string()).data(serde_json::to_string(event).unwrap_or_default())
}

/// Long polling, for where event streams don't get through: answers as soon as
/// there's anything after `after`, or after 25 seconds with nothing.
pub async fn poll(State(state): State<AppState>, user: User, Path(slug): Path<String>, Query(query): Query<After>) -> ApiResult<Json<Value>> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    let after = query.after.unwrap_or(0);
    let mut signals = state.hub.subscribe(game.id);
    state.hub.touch(game.id, me.user_id);
    let mut events = state.hub.after(game.id, after, EVENTS_PER_READ)?;
    if events.is_empty() {
        let waited = tokio::time::timeout(POLL_WAIT, async {
            loop {
                match signals.recv().await {
                    Ok(Signal::Stored) | Err(RecvError::Lagged(_)) => return true,
                    Ok(Signal::Presence(_)) => {}
                    Err(RecvError::Closed) => return false,
                }
            }
        })
        .await;
        if waited == Ok(true) {
            events = state.hub.after(game.id, after, EVENTS_PER_READ)?;
        }
    }
    Ok(Json(json!({"events": events, "online": state.hub.online(game.id)})))
}
