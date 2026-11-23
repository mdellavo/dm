//! The game API. Anyone signed in can see a game's lobby by its link; everything
//! else about a game is for its members, apart from what its spectator link shows.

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
use crate::limits;
use crate::store::{self, GameRow, Member, PlayedRound};

const MAX_PARTY: usize = 6;
const MAX_PREMISE_CHARS: usize = 1_000;
/// Actions one player can have waiting for a round, so nobody floods the DM.
const MAX_PENDING_PER_PLAYER: usize = 3;
const MAX_INVITE_USES: u32 = 20;
/// Requests waiting at once, so a game's link can't be used to flood its party.
const MAX_PENDING_REQUESTS: usize = 20;
const MAX_EMAIL_INVITES_PER_DAY: usize = 20;
const MAX_CHAT_CHARS: usize = 1_000;
/// Event streams one player can have open on a game, across tabs and devices.
const MAX_STREAMS_PER_PLAYER: usize = 8;
/// Chat messages in the game view; older ones are fetched as the player scrolls.
const CHAT_PAGE: usize = 50;
/// At most this many messages from one player in `CHAT_WINDOW_MS`.
const CHAT_BURST: usize = 10;
const CHAT_WINDOW_MS: i64 = 15_000;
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

/// The prompt library, for starting a game.
pub async fn prompts(State(state): State<AppState>) -> Json<Value> {
    Json(json!({"prompts": *state.prompts}))
}

#[derive(Deserialize)]
pub struct NewGame {
    premise: String,
    prompt_id: Option<String>,
}

pub async fn create_game(State(state): State<AppState>, user: User, Json(new): Json<NewGame>) -> ApiResult<(StatusCode, Json<Value>)> {
    let name = user.name()?;
    let premise = new.premise.trim();
    if premise.is_empty() || premise.chars().count() > MAX_PREMISE_CHARS {
        return Err(ApiError::BadRequest(format!("A premise is 1 to {MAX_PREMISE_CHARS} characters.")));
    }
    if let Some(id) = &new.prompt_id
        && !state.prompts.iter().any(|prompt| &prompt.id == id)
    {
        return Err(ApiError::BadRequest("There's no prompt by that name.".to_string()));
    }
    state.limiter.check(limits::GAMES_PER_USER, &user.id.to_string())?;
    let (running, owned) = store::running_counts(&state.db, user.id)?;
    let settings = state.tables.settings.get();
    if owned >= settings.max_games_per_user {
        return Err(ApiError::TooMany(format!("You have {owned} games going. End one before starting another.")));
    }
    if running >= settings.max_active_games {
        return Err(ApiError::TooMany("There are as many games going as the server can run. Try again later.".to_string()));
    }
    // How the map is drawn follows from the story: its prompt's, or the premise's era.
    let tileset = crate::prompts::tileset_for(&state.prompts, new.prompt_id.as_deref(), premise);
    let game = store::create(&state.db, user.id, name, &store::NewGame { premise, tileset: &tileset, prompt_id: new.prompt_id.as_deref() })?;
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
    let (game, last_seq) = &fresh(state, game)?;
    let members = store::members(&state.db, game.id)?;
    let online = state.hub.online(game.id);
    let Some(me) = members.iter().find(|member| member.user_id == user.id) else {
        // What someone with the link may see: the premise, the party, and where they
        // stand, whether invited by email or waiting on a request.
        let request = store::latest_request(&state.db, game.id, user.id)?;
        return Ok(json!({
            "slug": game.slug, "premise": game.premise, "status": game.status, "round": game.round,
            "banned": store::is_banned(&state.db, game.id, user.id)?,
            "member": false, "party": members.iter().map(|member| &member.name).collect::<Vec<_>>(),
            "full": members.len() >= MAX_PARTY,
            "invited_by": store::email_invited_by(&state.db, game.id, &user.email)?,
            "request": request.map(|request| json!({"status": request.status, "decided_by": request.decided_by, "created_at": request.created_at})),
        }));
    };
    let pending: Vec<Value> = store::pending_actions(&state.db, game.id)?.iter().filter(|action| action.user_id != store::SYSTEM).map(|action| pending_view(action, &members)).collect();
    Ok(json!({
        "slug": game.slug, "premise": game.premise, "status": game.status, "round": game.round, "owner_id": game.owner_id, "tileset": game.tileset,
        "tone": crate::prompts::tone_for(&state.prompts, game.prompt_id.as_deref(), &game.premise),
        "best_party": game.prompt_id.as_deref().and_then(|id| state.prompts.iter().find(|prompt| prompt.id == id)).and_then(|prompt| prompt.party.clone()),
        "member": true, "me": me, "members": members_view(&members, &online), "state": game.state.party_view(), "pending": pending,
        "rounds": store::rounds(&state.db, game.id)?, "last_seq": last_seq,
        "playing": state.tables.is_playing(game.id).then_some(game.round), "paused": state.tables.paused(game.id), "plays_at": state.tables.plays_at(game.id, game.round),
        "requests": store::pending_requests(&state.db, game.id)?,
        "chat": store::chat(&state.db, game.id, None, CHAT_PAGE)?,
        "watch_url": store::watch_token(&state.db, game.id)?.map(|token| watch_url(state, &token)), "watching": state.hub.watching(game.id),
    }))
}

/// The party as players and spectators see it, and who has the game open.
pub(crate) fn members_view(members: &[Member], online: &[i64]) -> Vec<Value> {
    members
        .iter()
        .map(|member| json!({"user_id": member.user_id, "name": member.name, "role": member.role, "entity_id": member.entity_id, "online": online.contains(&member.user_id)}))
        .collect()
}

/// The game as it is now, and the number of the last event already in it. The number
/// is read first, so anything that happens partway through is in the game, sent
/// again as an event after that number, or both, but never neither. A page that
/// gets an event twice must cope (`sent_at` tells actions apart).
pub(crate) fn fresh(state: &AppState, game: &GameRow) -> ApiResult<(GameRow, i64)> {
    let last_seq = state.hub.last_seq(game.id)?;
    let game = store::by_id(&state.db, game.id)?.ok_or(ApiError::NotFound)?;
    Ok((game, last_seq))
}

pub(crate) fn pending_view(action: &Action, members: &[Member]) -> Value {
    let name = members.iter().find(|member| member.user_id.to_string() == action.user_id).map(|member| member.name.as_str());
    json!({"user_id": action.user_id.parse::<i64>().ok(), "name": name, "text": action.text, "sent_at": action.sent_at_ms})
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
    state.limiter.check(limits::INVITE_LINKS_PER_USER, &user.id.to_string())?;
    let token = store::create_invite(&state.db, game.id, user.id, uses)?;
    let url = format!("{}/g/{}?invite={token}", state.config.public_url, game.slug);
    Ok((StatusCode::CREATED, Json(json!({"token": token, "url": url, "uses": uses}))))
}

#[derive(Deserialize, Default)]
pub struct Join {
    /// An invite link's token. Without one, joining needs an invite to the address
    /// the caller signed in with.
    invite: Option<String>,
}

pub async fn join(State(state): State<AppState>, user: User, Path(slug): Path<String>, body: Option<Json<Join>>) -> ApiResult<Json<Value>> {
    let join = body.map(|Json(join)| join).unwrap_or_default();
    let name = user.name()?.to_string();
    let game = find(&state, &slug)?;
    if store::member(&state.db, game.id, user.id)?.is_some() {
        return Ok(Json(game_view(&state, &game, &user)?));
    }
    check_room(&state, &game)?;
    let how = match &join.invite {
        Some(token) if store::redeem_invite(&state.db, game.id, token)? => "invite link",
        Some(_) => return Err(ApiError::Forbidden("That invite isn't good any more. Ask the party for a new one.".to_string())),
        None if store::use_email_invite(&state.db, game.id, &user.email)? => "email invite",
        None => return Err(ApiError::Forbidden("You need an invite to join. Ask the party to let you in.".to_string())),
    };
    admit(&state, &game, user.id, &name, how)?;
    let game = find(&state, &slug)?;
    Ok(Json(game_view(&state, &game, &user)?))
}

/// Whether the game can take another player.
fn check_room(state: &AppState, game: &GameRow) -> ApiResult<()> {
    if game.status == store::OVER {
        return Err(ApiError::Conflict("This game is over.".to_string()));
    }
    if store::members(&state.db, game.id)?.len() >= MAX_PARTY {
        return Err(ApiError::Conflict(format!("The party is full at {MAX_PARTY}.")));
    }
    Ok(())
}

/// Makes someone a member, however they got in, and tells the party. Nobody banned
/// from the game gets in, whatever invite they have.
fn admit(state: &AppState, game: &GameRow, user_id: i64, name: &str, how: &str) -> ApiResult<Member> {
    refuse_banned(state, game, user_id)?;
    let member = store::add_member(&state.db, game, user_id, name)?;
    store::settle_requests_for(&state.db, game.id, user_id)?;
    state.tables.log(game, "joined", json!({"user_id": user_id, "name": name, "entity_id": member.entity_id, "how": how}));
    let game = store::by_id(&state.db, game.id)?.ok_or(ApiError::NotFound)?;
    let entity = game.state.entity(&member.entity_id).cloned();
    state.hub.publish(game.id, "member_joined", json!({"member": member, "entity": entity}))?;
    Ok(member)
}

/// Refuses someone banned from the game.
fn refuse_banned(state: &AppState, game: &GameRow, user_id: i64) -> ApiResult<()> {
    if store::is_banned(&state.db, game.id, user_id)? {
        return Err(ApiError::Forbidden("You've been removed from this game and can't join it again.".to_string()));
    }
    Ok(())
}

/// Asks the party to be let in, for someone with the link but no invite.
pub async fn request_to_join(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<(StatusCode, Json<Value>)> {
    user.name()?;
    let game = find(&state, &slug)?;
    refuse_banned(&state, &game, user.id)?;
    if store::member(&state.db, game.id, user.id)?.is_some() {
        return Err(ApiError::Conflict("You're already in this game.".to_string()));
    }
    check_room(&state, &game)?;
    if let Some(latest) = store::latest_request(&state.db, game.id, user.id)?
        && latest.status == store::DENIED
        && now_ms() - latest.created_at < store::DENIED_FOR_MS
    {
        return Err(ApiError::Forbidden("The party said no to your last request. You can ask again tomorrow.".to_string()));
    }
    if store::pending_requests(&state.db, game.id)?.len() >= MAX_PENDING_REQUESTS {
        return Err(ApiError::TooMany("Lots of people are waiting to join already. Try again later.".to_string()));
    }
    state.limiter.check(limits::JOIN_REQUESTS_PER_USER, &user.id.to_string())?;
    let (request, new) = store::request_to_join(&state.db, game.id, user.id)?;
    if new {
        state.hub.publish(game.id, "join_requested", json!({"request": request}))?;
    }
    Ok((StatusCode::CREATED, Json(json!({"request": request}))))
}

#[derive(Deserialize)]
pub struct Decision {
    approve: bool,
}

/// Lets someone in, or doesn't. Any member can decide; the first decision stands.
pub async fn decide(State(state): State<AppState>, user: User, Path((slug, id)): Path<(String, i64)>, Json(decision): Json<Decision>) -> ApiResult<Json<Value>> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    let request = store::request_by_id(&state.db, game.id, id)?.ok_or(ApiError::NotFound)?;
    if decision.approve {
        check_room(&state, &game)?;
        refuse_banned(&state, &game, request.user_id)?;
    }
    if !store::decide_request(&state.db, game.id, id, decision.approve, user.id)? {
        let settled = store::request_by_id(&state.db, game.id, id)?.ok_or(ApiError::NotFound)?;
        let by = settled.decided_by.unwrap_or_else(|| "someone".to_string());
        let what = if settled.status == store::APPROVED { "let in" } else { "turned away" };
        return Err(ApiError::Conflict(format!("{} was already {what} by {by}.", settled.name)));
    }
    if decision.approve {
        admit(&state, &game, request.user_id, &request.name, &format!("request approved by {}", me.name))?;
    }
    state.tables.log(&game, "request_decided", json!({"request": id, "user_id": request.user_id, "approved": decision.approve, "by": me.user_id}));
    state.hub.publish(game.id, "request_decided", json!({"id": id, "name": request.name, "approved": decision.approve, "by": me.name}))?;
    Ok(Json(json!({"approved": decision.approve})))
}

#[derive(Deserialize)]
pub struct EmailInvite {
    email: String,
}

/// Invites an address. Whoever signs in with it can join without asking.
pub async fn invite_by_email(State(state): State<AppState>, user: User, Path(slug): Path<String>, Json(invite): Json<EmailInvite>) -> ApiResult<StatusCode> {
    let (game, me, members) = as_member(&state, &slug, &user)?;
    check_room(&state, &game)?;
    let email = crate::auth::normalize_email(&invite.email).ok_or_else(|| ApiError::BadRequest("That doesn't look like an email address.".to_string()))?;
    let taken: bool = state.db.with(|connection| {
        connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM users JOIN game_members ON game_members.user_id = users.id WHERE game_members.game_id = ?1 AND users.email = ?2)",
            rusqlite::params![game.id, email],
            |row| row.get(0),
        )
    })?;
    if taken {
        return Err(ApiError::Conflict("They're already in the party.".to_string()));
    }
    if store::email_invites_today(&state.db, game.id)? >= MAX_EMAIL_INVITES_PER_DAY {
        return Err(ApiError::TooMany("That's as many email invites as a game can send in a day.".to_string()));
    }
    state.limiter.check(limits::EMAIL_INVITES_PER_USER, &user.id.to_string())?;
    if store::invite_email(&state.db, game.id, &email, user.id)? {
        let party: Vec<&str> = members.iter().map(|member| member.name.as_str()).collect();
        state.mailer.send(crate::mail::Email {
            to: email.clone(),
            subject: format!("{} invited you to an adventure", me.name),
            body: format!(
                "{} invited you to play a tabletop adventure with Claude as the Dungeon Master.\n\n{}\n\nThe party so far: {}.\n\n\
                 Join here, signing in with this address:\n\n{}/g/{}\n",
                me.name,
                game.premise,
                party.join(", "),
                state.config.public_url,
                game.slug
            ),
        });
        state.tables.log(&game, "email_invite", json!({"by": user.id}));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct NewChat {
    text: String,
}

/// The party talking among themselves. Chat is out of character: it's shown to the
/// party but never put in front of the DM.
pub async fn send_chat(State(state): State<AppState>, user: User, Path(slug): Path<String>, Json(new): Json<NewChat>) -> ApiResult<(StatusCode, Json<Value>)> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    let text = new.text.trim();
    if text.is_empty() {
        return Err(ApiError::BadRequest("Say something first.".to_string()));
    }
    if text.chars().count() > MAX_CHAT_CHARS {
        return Err(ApiError::BadRequest(format!("A message is at most {MAX_CHAT_CHARS} characters.")));
    }
    if store::chat_count_since(&state.db, game.id, me.user_id, now_ms() - CHAT_WINDOW_MS)? >= CHAT_BURST {
        return Err(ApiError::TooMany("Slow down a little.".to_string()));
    }
    let message = store::add_chat(&state.db, game.id, &me, text)?;
    state.hub.publish(game.id, "chat", json!({"message": message}))?;
    Ok((StatusCode::CREATED, Json(json!({"message": message}))))
}

#[derive(Deserialize)]
pub struct Before {
    before: Option<i64>,
}

/// Older chat, a page at a time.
pub async fn chat_history(State(state): State<AppState>, user: User, Path(slug): Path<String>, Query(query): Query<Before>) -> ApiResult<Json<Value>> {
    let (game, _, _) = as_member(&state, &slug, &user)?;
    Ok(Json(json!({"messages": store::chat(&state.db, game.id, query.before, CHAT_PAGE)?})))
}

#[derive(Deserialize)]
pub struct After {
    pub(crate) after: Option<i64>,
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
    if state.hub.streams(game.id, me.user_id) >= MAX_STREAMS_PER_PLAYER {
        return Err(ApiError::TooMany("This game is open in a lot of tabs. Close some and reload.".to_string()));
    }
    let presence = state.hub.arrive(game.id, me.user_id);
    Ok(event_stream(&state, game.id, resume_from(&headers, &query), presence, Audience::Member(me.user_id)))
}

/// Where a stream picks up: after the last event the browser saw, if it's
/// reconnecting, or after `?after=`.
pub(crate) fn resume_from(headers: &HeaderMap, query: &After) -> i64 {
    let last_event = headers.get("last-event-id").and_then(|value| value.to_str().ok()).and_then(|value| value.parse().ok());
    last_event.or(query.after).unwrap_or(0)
}

/// A game's events as server-sent events, for as long as `here` (whatever counts
/// the listener as present) is held. For a spectator, `watching` is the link's
/// token: only `SPECTATOR_EVENTS` are sent, and the stream ends with `watch_closed`
/// once the link is turned off.
/// Who an event stream is for, which decides what it carries and when it ends.
pub(crate) enum Audience {
    /// A member, by user ID: everything, until they're no longer in the game.
    Member(i64),
    /// A spectator: only `SPECTATOR_EVENTS`, until their link (if they came by one)
    /// changes. Admins watch without one.
    Spectator(Option<String>),
}

/// A game's events as they happen, from after `last`, for `audience`. `here` is kept
/// for as long as the stream is open (presence).
pub(crate) fn event_stream<Here: Send + 'static>(
    state: &AppState,
    game_id: i64,
    mut last: i64,
    here: Here,
    audience: Audience,
) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>> + use<Here>> {
    let mut signals = state.hub.subscribe(game_id);
    let mut closing = state.hub.closing();
    let (hub, db) = (state.hub.clone(), state.db.clone());

    let stream = async_stream::stream! {
        let _here = here;
        yield Ok(SseEvent::default().data(presence_event(&hub.online(game_id), hub.watching(game_id)).to_string()));
        // A round being written as they arrive is picked up from where it's got to.
        if let Some(draft) = hub.draft(game_id) {
            yield Ok(SseEvent::default().data(draft.to_string()));
        }
        loop {
            if *closing.borrow() {
                return;
            }
            match &audience {
                Audience::Spectator(Some(token)) if !matches!(store::watch_token(&db, game_id), Ok(Some(current)) if &current == token) => {
                    yield Ok(SseEvent::default().data(json!({"kind": "watch_closed"}).to_string()));
                    return;
                }
                // Taken out of the game: nothing more of it, the party's chat least of all.
                Audience::Member(user_id) if !matches!(store::member(&db, game_id, *user_id), Ok(Some(_))) => {
                    yield Ok(SseEvent::default().data(json!({"kind": "removed"}).to_string()));
                    return;
                }
                _ => {}
            }
            match hub.after(game_id, last, EVENTS_PER_READ) {
                Ok(events) => {
                    let full = events.len() == EVENTS_PER_READ;
                    for event in events {
                        last = event.seq;
                        if matches!(audience, Audience::Member(_)) || for_spectators(&event) {
                            yield Ok(sse_event(&event));
                        }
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
                // Ends at shutdown; the browser reconnects and resumes from `last`.
                let signal = tokio::select! {
                    signal = signals.recv() => signal,
                    _ = closing.wait_for(|closing| *closing) => return,
                };
                match signal {
                    Ok(Signal::Stored) | Err(RecvError::Lagged(_)) => break,
                    Ok(Signal::Presence { online, watching }) => yield Ok(SseEvent::default().data(presence_event(&online, watching).to_string())),
                    Ok(Signal::Draft) => {
                        if let Some(draft) = hub.draft(game_id) {
                            yield Ok(SseEvent::default().data(draft.to_string()));
                        }
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20)))
}

fn sse_event(event: &Event) -> SseEvent {
    SseEvent::default().id(event.seq.to_string()).data(serde_json::to_string(event).unwrap_or_default())
}

/// Long polling, for where event streams don't get through: answers as soon as
/// there's anything after `after`, or after 25 seconds with nothing.
pub async fn poll(State(state): State<AppState>, user: User, Path(slug): Path<String>, Query(query): Query<After>) -> ApiResult<Json<Value>> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    state.hub.touch(game.id, me.user_id);
    let events = wait_for_events(&state, game.id, query.after.unwrap_or(0)).await?;
    Ok(Json(json!({"events": events, "online": state.hub.online(game.id), "watching": state.hub.watching(game.id)})))
}

/// Events after `after`, waiting up to 25 seconds for one if there are none yet.
pub(crate) async fn wait_for_events(state: &AppState, game_id: i64, after: i64) -> ApiResult<Vec<Event>> {
    let mut signals = state.hub.subscribe(game_id);
    let mut closing = state.hub.closing();
    let events = state.hub.after(game_id, after, EVENTS_PER_READ)?;
    if !events.is_empty() {
        return Ok(events);
    }
    let waited = tokio::time::timeout(POLL_WAIT, async {
        loop {
            let signal = tokio::select! {
                signal = signals.recv() => signal,
                _ = closing.wait_for(|closing| *closing) => return false,
            };
            match signal {
                Ok(Signal::Stored) | Err(RecvError::Lagged(_)) => return true,
                // Long polling shows rounds when they're done, not as they're written.
                Ok(Signal::Presence { .. } | Signal::Draft) => {}
                Err(RecvError::Closed) => return false,
            }
        }
    })
    .await;
    Ok(if waited == Ok(true) { state.hub.after(game_id, after, EVENTS_PER_READ)? } else { Vec::new() })
}

// Spectators: anyone with a game's spectator link can watch it, signed in or not.
// They see the story, the map and the party, but never the party's chat, who's
// asking to join, or anyone's email address, and they can't change anything.

/// What spectators are sent, out of everything that happens in a game. Anything
/// new stays out until it's added here.
const SPECTATOR_EVENTS: &[&str] =
    &["game_started", "member_joined", "member_left", "action", "round_started", "round_played", "round_failed", "paused", "game_over", "round_timer", "world_changed", "rewound", "announcement"];
/// Spectators' event streams open on one game at once.
const MAX_SPECTATORS: usize = 50;

pub(crate) fn for_spectators(event: &Event) -> bool {
    SPECTATOR_EVENTS.contains(&event.kind.as_str())
}

#[derive(Deserialize)]
pub struct Watching {
    on: bool,
}

/// Turns the game's spectator link on, as a new link that replaces any old one, or
/// off. Only the owner can, since it shows the party's game to people outside it.
pub async fn set_watching(State(state): State<AppState>, user: User, Path(slug): Path<String>, Json(request): Json<Watching>) -> ApiResult<Json<Value>> {
    let (game, me, _) = as_member(&state, &slug, &user)?;
    if me.role != store::OWNER {
        return Err(ApiError::Forbidden("Only whoever made the game can share it with spectators.".to_string()));
    }
    let token = request.on.then(crate::secret::token);
    store::set_watch_token(&state.db, game.id, token.as_deref())?;
    state.tables.log(&game, "watch_link", json!({"on": request.on}));
    // Wakes spectators' streams, which end if their link has gone.
    state.hub.publish(game.id, "watch_changed", json!({"on": request.on}))?;
    Ok(Json(json!({"watch_url": token.map(|token| watch_url(&state, &token))})))
}

fn watch_url(state: &AppState, token: &str) -> String {
    format!("{}/watch/{token}", state.config.public_url)
}

/// The game behind a spectator link, or 404 if the link is off or never was.
fn watched(state: &AppState, token: &str) -> ApiResult<GameRow> {
    store::by_watch_token(&state.db, token)?.ok_or(ApiError::NotFound)
}

/// A game as spectators see it.
pub async fn watch_game(State(state): State<AppState>, Path(token): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(spectator_view(&state, &watched(&state, &token)?)?))
}

/// A game as spectators see it: the party's view, without its chat or who's asking
/// to join. Admins watch through it too.
pub(crate) fn spectator_view(state: &AppState, game: &GameRow) -> ApiResult<Value> {
    let (game, last_seq) = &fresh(state, game)?;
    let members = store::members(&state.db, game.id)?;
    let online = state.hub.online(game.id);
    let pending: Vec<Value> = store::pending_actions(&state.db, game.id)?.iter().filter(|action| action.user_id != store::SYSTEM).map(|action| pending_view(action, &members)).collect();
    Ok(json!({
        "premise": game.premise, "status": game.status, "round": game.round, "owner_id": game.owner_id, "tileset": game.tileset,
        "tone": crate::prompts::tone_for(&state.prompts, game.prompt_id.as_deref(), &game.premise),
        "member": false, "spectator": true, "members": members_view(&members, &online), "state": game.state.party_view(), "pending": pending,
        "rounds": store::rounds(&state.db, game.id)?, "last_seq": last_seq,
        "playing": state.tables.is_playing(game.id).then_some(game.round), "paused": state.tables.paused(game.id), "plays_at": state.tables.plays_at(game.id, game.round),
        "watching": state.hub.watching(game.id),
    }))
}

/// A spectator's event stream: like a member's, without chat and join requests.
pub async fn watch_events(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(query): Query<After>,
    headers: HeaderMap,
) -> ApiResult<Sse<impl Stream<Item = Result<SseEvent, Infallible>>>> {
    let game = watched(&state, &token)?;
    let watcher = state.hub.watch(game.id, MAX_SPECTATORS).ok_or_else(|| ApiError::TooMany("Lots of people are watching this game. Try again later.".to_string()))?;
    Ok(event_stream(&state, game.id, resume_from(&headers, &query), watcher, Audience::Spectator(Some(token))))
}

/// Long polling for spectators. Spectators who poll aren't counted as watching.
pub async fn watch_poll(State(state): State<AppState>, Path(token): Path<String>, Query(query): Query<After>) -> ApiResult<Json<Value>> {
    let game = watched(&state, &token)?;
    let events: Vec<Event> = wait_for_events(&state, game.id, query.after.unwrap_or(0)).await?;
    // The link may have been turned off while waiting.
    watched(&state, &token)?;
    // Filtered after the wait, so a poll that only saw chat still moves on past it.
    let last = events.last().map(|event| event.seq);
    let events: Vec<&Event> = events.iter().filter(|event| for_spectators(event)).collect();
    Ok(Json(json!({"events": events, "last_seq": last, "online": state.hub.online(game.id), "watching": state.hub.watching(game.id)})))
}

// Notifications: a device's subscription, and which games a player wants to hear about.

/// The server's public key, which a browser subscribes with. 404 if there are no
/// notifications on this server.
pub async fn push_key(State(state): State<AppState>) -> ApiResult<Json<Value>> {
    let push = state.push.as_ref().ok_or(ApiError::NotFound)?;
    Ok(Json(json!({"public_key": push.public_key()})))
}

/// Remembers this device for the player's notifications. The body is what the
/// browser's `PushSubscription.toJSON()` gives.
pub async fn subscribe(State(state): State<AppState>, user: User, Json(subscription): Json<crate::push::Subscription>) -> ApiResult<StatusCode> {
    let push = state.push.as_ref().ok_or(ApiError::NotFound)?;
    state.limiter.check(limits::PUSH_DEVICES_PER_USER, &user.id.to_string())?;
    push.check(&subscription).map_err(|_| ApiError::BadRequest("This browser's notifications can't be used here.".to_string()))?;
    store::save_subscription(&state.db, user.id, &subscription)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Unsubscribe {
    endpoint: String,
}

/// Forgets one of the player's devices.
pub async fn unsubscribe(State(state): State<AppState>, user: User, Json(request): Json<Unsubscribe>) -> ApiResult<StatusCode> {
    store::delete_subscription(&state.db, &request.endpoint, Some(user.id))?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Notify {
    on: bool,
}

/// Turns notifications for this game on or off for the caller.
pub async fn set_notify(State(state): State<AppState>, user: User, Path(slug): Path<String>, Json(request): Json<Notify>) -> ApiResult<StatusCode> {
    let (game, _, _) = as_member(&state, &slug, &user)?;
    store::set_notify(&state.db, game.id, user.id, request.on)?;
    Ok(StatusCode::NO_CONTENT)
}

/// The party's journal for a game: everyone and everything it has seen, from the
/// world after each round (`dm_engine::journal`), and the world now.
pub(crate) fn journal_for(state: &AppState, game: &GameRow) -> ApiResult<Json<Value>> {
    let mut worlds = store::logged_worlds(&state.db, game.id, game.round)?;
    worlds.push((game.round.saturating_sub(1), game.state.clone()));
    Ok(Json(serde_json::to_value(dm_engine::journal::journal(&worlds)).map_err(anyhow::Error::from)?))
}

/// GET /games/{slug}/journal: the party's journal, for a member.
pub async fn journal(State(state): State<AppState>, user: User, Path(slug): Path<String>) -> ApiResult<Json<Value>> {
    let (game, _, _) = as_member(&state, &slug, &user)?;
    journal_for(&state, &game)
}

/// GET /watch/{token}/journal: the party's journal, for a spectator.
pub async fn watch_journal(State(state): State<AppState>, Path(token): Path<String>) -> ApiResult<Json<Value>> {
    let game = watched(&state, &token)?;
    journal_for(&state, &game)
}
