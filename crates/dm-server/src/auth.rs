//! Signing in by email (and, in `google`, with Google). Asking to sign in sends a link and a six-digit code; either
//! one finishes it, once, within 15 minutes, and starts a 30-day session kept in an
//! HttpOnly cookie. There are no passwords, and an account is made the first time an
//! address signs in.

use axum::Json;
use axum::extract::{FromRequestParts, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::db::now_ms;
use crate::error::{ApiError, ApiResult};
use crate::limits::{self, ClientIp};
use crate::mail::Email;
use crate::secret;

pub const COOKIE_NAME: &str = "dm_session";
const LOGIN_TTL_MS: i64 = 15 * 60 * 1000;
const SESSION_TTL_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// Sign-in emails one address can be sent in an hour.
const LOGINS_PER_HOUR: i64 = 5;
/// Wrong codes before a sign-in has to be asked for again.
const MAX_CODE_ATTEMPTS: i64 = 5;
const MAX_NAME_CHARS: usize = 40;
const HOUR_MS: i64 = 60 * 60 * 1000;

#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub display_name: Option<String>,
}

impl User {
    /// Their display name, or an error saying to pick one, for anything other
    /// players will see.
    pub fn name(&self) -> ApiResult<&str> {
        self.display_name.as_deref().ok_or_else(|| ApiError::Conflict("Pick a display name first.".to_string()))
    }
}

/// The signed-in user. A handler that takes one answers 401 to anyone else.
impl FromRequestParts<AppState> for User {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let token = session_cookie(&parts.headers).ok_or(ApiError::Unauthorized)?;
        user_for_session(state, &token)?.ok_or(ApiError::Unauthorized)
    }
}

fn session_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE_NAME)?.strip_prefix('=').map(str::to_string))
        .filter(|token| !token.is_empty())
}

fn user_for_session(state: &AppState, token: &str) -> ApiResult<Option<User>> {
    let now = now_ms();
    let hash = secret::hash(token);
    Ok(state.db.with(|connection| {
        let found = connection
            .query_row(
                "SELECT users.id, users.email, users.display_name, sessions.last_seen FROM sessions \
                 JOIN users ON users.id = sessions.user_id \
                 WHERE sessions.token_hash = ?1 AND sessions.expires_at > ?2 AND users.disabled_at IS NULL",
                params![hash, now],
                |row| Ok((User { id: row.get(0)?, email: row.get(1)?, display_name: row.get(2)? }, row.get::<_, i64>(3)?)),
            )
            .optional()?;
        // Noting use at most hourly is enough to tell live sessions from stale ones.
        if let Some((_, last_seen)) = &found
            && now - last_seen > HOUR_MS
        {
            connection.execute("UPDATE sessions SET last_seen = ?1 WHERE token_hash = ?2", params![now, hash])?;
        }
        Ok(found.map(|(user, _)| user))
    })?)
}

#[derive(Deserialize)]
pub struct LoginRequest {
    email: String,
}

/// Sends a sign-in link and code. Answers the same whether or not the address has an
/// account, so it can't be used to find out who plays.
pub async fn login(State(state): State<AppState>, ClientIp(ip): ClientIp, Json(request): Json<LoginRequest>) -> ApiResult<StatusCode> {
    state.limiter.check(limits::LOGINS_PER_IP, &ip.to_string())?;
    let email = normalize_email(&request.email).ok_or_else(|| ApiError::BadRequest("That doesn't look like an email address.".to_string()))?;
    let now = now_ms();
    let recent: i64 = state.db.with(|connection| {
        connection.query_row("SELECT COUNT(*) FROM login_tokens WHERE email = ?1 AND created_at > ?2", params![email, now - HOUR_MS], |row| row.get(0))
    })?;
    if recent >= LOGINS_PER_HOUR {
        return Err(ApiError::TooMany("That's a lot of sign-in emails. Try again in an hour.".to_string()));
    }
    let (token, code) = (secret::token(), secret::code());
    state.db.with(|connection| {
        connection.execute(
            "INSERT INTO login_tokens (email, token_hash, code_hash, created_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![email, secret::hash(&token), secret::hash(&code), now, now + LOGIN_TTL_MS],
        )
    })?;
    state.mailer.send(Email {
        to: email,
        subject: format!("Your sign-in code is {code}"),
        body: format!(
            "Sign in to the game with this link:\n\n{}/login?token={token}\n\nOr type this code: {code}\n\n\
             Both work once, for 15 minutes. If you didn't ask to sign in, ignore this email.",
            state.config.public_url
        ),
    });
    Ok(StatusCode::NO_CONTENT)
}

/// Either the link's token, or the email address and its code.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum VerifyRequest {
    Link { token: String },
    Code { email: String, code: String },
}

pub async fn verify(State(state): State<AppState>, ClientIp(ip): ClientIp, Json(request): Json<VerifyRequest>) -> ApiResult<Response> {
    state.limiter.check(limits::VERIFIES_PER_IP, &ip.to_string())?;
    let now = now_ms();
    let email = match request {
        VerifyRequest::Link { token } => state.db.with(|connection| {
            let email: Option<String> = connection
                .query_row(
                    "UPDATE login_tokens SET used_at = ?2 WHERE token_hash = ?1 AND used_at IS NULL AND expires_at > ?2 RETURNING email",
                    params![secret::hash(&token), now],
                    |row| row.get(0),
                )
                .optional()?;
            Ok(email)
        })?,
        VerifyRequest::Code { email, code } => {
            let email = normalize_email(&email).ok_or(ApiError::BadRequest("That doesn't look like an email address.".to_string()))?;
            state.db.with(|connection| {
                // Only the latest sign-in for the address takes a code.
                let latest: Option<(i64, String, i64)> = connection
                    .query_row(
                        "SELECT id, code_hash, attempts FROM login_tokens WHERE email = ?1 AND used_at IS NULL AND expires_at > ?2 \
                         ORDER BY id DESC LIMIT 1",
                        params![email, now],
                        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                    )
                    .optional()?;
                let Some((id, code_hash, attempts)) = latest else { return Ok(None) };
                if attempts >= MAX_CODE_ATTEMPTS {
                    return Ok(None);
                }
                if code_hash != secret::hash(code.trim()) {
                    connection.execute("UPDATE login_tokens SET attempts = attempts + 1 WHERE id = ?1", params![id])?;
                    return Ok(None);
                }
                connection.execute("UPDATE login_tokens SET used_at = ?2 WHERE id = ?1", params![id, now])?;
                Ok(Some(email))
            })?
        }
    };
    let email = email.ok_or_else(|| ApiError::BadRequest("That sign-in link or code isn't valid any more. Ask for a new one.".to_string()))?;

    let (user, cookie) = start_session(&state, &email, None)?;
    Ok(([(SET_COOKIE, cookie)], Json(Me::new(&state, user))).into_response())
}

/// Signs `email` in, making their account if it's new, and returns the cookie that
/// carries the session. `name` becomes their display name if they don't have one yet
/// and it's a valid one.
pub(crate) fn start_session(state: &AppState, email: &str, name: Option<&str>) -> ApiResult<(User, HeaderValue)> {
    let now = now_ms();
    let session = secret::token();
    let name = name.and_then(clean_name);
    let user = state.db.with(|connection| {
        connection.execute("INSERT INTO users (email, created_at) VALUES (?1, ?2) ON CONFLICT (email) DO NOTHING", params![email, now])?;
        if let Some(name) = &name {
            connection.execute("UPDATE users SET display_name = ?1 WHERE email = ?2 AND display_name IS NULL", params![name, email])?;
        }
        let (user, disabled) = connection.query_row("SELECT id, email, display_name, disabled_at FROM users WHERE email = ?1", params![email], |row| {
            Ok((User { id: row.get(0)?, email: row.get(1)?, display_name: row.get(2)? }, row.get::<_, Option<i64>>(3)?.is_some()))
        })?;
        if disabled {
            return Ok(None);
        }
        connection.execute(
            "INSERT INTO sessions (token_hash, user_id, created_at, last_seen, expires_at) VALUES (?1, ?2, ?3, ?3, ?4)",
            params![secret::hash(&session), user.id, now, now + SESSION_TTL_MS],
        )?;
        Ok(Some(user))
    })?;
    let user = user.ok_or_else(|| ApiError::Forbidden("This account has been turned off. Ask whoever runs the game if you think that's a mistake.".to_string()))?;
    let cookie = format!(
        "{COOKIE_NAME}={session}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}{}",
        SESSION_TTL_MS / 1000,
        if state.config.https() { "; Secure" } else { "" }
    );
    Ok((user, HeaderValue::from_str(&cookie).map_err(anyhow::Error::from)?))
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = session_cookie(&headers) {
        state.db.with(|connection| connection.execute("DELETE FROM sessions WHERE token_hash = ?1", params![secret::hash(&token)]))?;
    }
    let cleared = format!("{COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    Ok(([(SET_COOKIE, HeaderValue::from_str(&cleared).map_err(anyhow::Error::from)?)], StatusCode::NO_CONTENT).into_response())
}

/// Who's signed in, and whether they may see the admin panel.
pub async fn me(State(state): State<AppState>, user: User) -> Json<Me> {
    Json(Me::new(&state, user))
}

#[derive(Serialize)]
pub struct Me {
    #[serde(flatten)]
    user: User,
    admin: bool,
}

impl Me {
    fn new(state: &AppState, user: User) -> Self {
        let admin = crate::admin::is_admin(state.config.admins_file.as_deref(), &user.email);
        Self { user, admin }
    }
}

#[derive(Deserialize)]
pub struct UpdateMe {
    display_name: String,
}

/// Sets the display name. Games already joined keep the name the player joined with.
pub async fn update_me(State(state): State<AppState>, user: User, Json(update): Json<UpdateMe>) -> ApiResult<Json<Me>> {
    let name = clean_name(&update.display_name).ok_or_else(|| ApiError::BadRequest(format!("A display name is 1 to {MAX_NAME_CHARS} characters.")))?;
    state.db.with(|connection| connection.execute("UPDATE users SET display_name = ?1 WHERE id = ?2", params![name, user.id]))?;
    Ok(Json(Me::new(&state, User { display_name: Some(name), ..user })))
}

/// A display name with its spaces tidied, or `None` if it's empty, too long, or has
/// control characters.
fn clean_name(name: &str) -> Option<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let valid = !name.is_empty() && name.chars().count() <= MAX_NAME_CHARS && !name.chars().any(char::is_control);
    valid.then_some(name)
}

/// Lowercased and trimmed, or `None` if it can't be an address.
pub(crate) fn normalize_email(email: &str) -> Option<String> {
    let email = email.trim().to_lowercase();
    let (local, domain) = email.split_once('@')?;
    let plausible = !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control() || c == ',' || c == ';');
    plausible.then_some(email)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_email_addresses() {
        assert_eq!(normalize_email("  Alice@Example.COM "), Some("alice@example.com".to_string()));
        for bad in ["", "alice", "@example.com", "alice@example", "alice@.com", "a b@example.com", "a@b.com,c@d.com"] {
            assert_eq!(normalize_email(bad), None, "{bad}");
        }
    }

    #[test]
    fn finds_the_session_cookie() {
        let mut headers = HeaderMap::new();
        headers.insert(COOKIE, HeaderValue::from_static("other=1; dm_session=abc; dm_session_x=2"));
        assert_eq!(session_cookie(&headers).as_deref(), Some("abc"));
        headers.insert(COOKIE, HeaderValue::from_static("dm_session="));
        assert_eq!(session_cookie(&headers), None);
    }
}
