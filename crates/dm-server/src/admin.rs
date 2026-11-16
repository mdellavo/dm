//! The admin panel's numbers: users, games, rounds and spend, overall and by day,
//! the latest games with what each cost, and every player with their games. Only people whose email is in the
//! admins file (`DM_ADMINS_FILE`) can see it; to anyone else it doesn't exist.

use std::path::Path as FilePath;

use axum::extract::{FromRequestParts, Path, State};
use axum::http::request::Parts;
use axum::Json;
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

/// A signed-in admin. Anyone else gets a 404, as if there were no panel.
pub struct Admin(pub User);

impl FromRequestParts<AppState> for Admin {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let user = User::from_request_parts(parts, state).await?;
        if is_admin(state.config.admins_file.as_deref(), &user.email) { Ok(Self(user)) } else { Err(ApiError::NotFound) }
    }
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

/// GET /admin/users/{id}: one player's games, latest first.
pub async fn user_games(State(state): State<AppState>, _admin: Admin, Path(id): Path<i64>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "games": store::user_games(&state.db, id)? })))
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
