//! An MCP server, over stdio, for running a dm instance from Claude (Claude Code,
//! Claude Desktop, or anything else that speaks MCP): usage and spend, games and
//! their logs, players, and moderation. It calls the server's admin API with an
//! admin's API token, so it can do what the admin pages can and nothing more.
//!
//! Configured by environment:
//! - `DM_URL`: the instance, like `https://dm.quuux.org` (default) or
//!   `http://127.0.0.1:8080`.
//! - `DM_ADMIN_TOKEN`: an API token, made on the admin page's API tokens section.
//!
//! MCP over stdio is JSON-RPC 2.0, a message a line. This answers `initialize`,
//! `ping`, `tools/list` and `tools/call`, which is all a tools-only server needs.

use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const DEFAULT_URL: &str = "https://dm.quuux.org";
/// The protocol versions this speaks; it answers in the client's if it's one of them.
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];
/// Longer answers are cut, so one big log can't swamp the conversation.
const MAX_TEXT_CHARS: usize = 120_000;

const INSTRUCTIONS: &str = "Tools for running a dm instance (a web app where Claude is the Dungeon Master for \
parties of players): usage and spend, games and each round's log of prompts and Claude's responses, players, \
and moderation. Times are Unix milliseconds and money is US dollars. Ending a game, removing a player (which \
also bans them from that game), turning an account off, signing a player out and changing the limits affect \
real people: say what you're about to do and why before doing it. Changes are kept in the audit log.";

#[tokio::main]
async fn main() -> Result<()> {
    let api = Api::from_env()?;
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(&api, &message).await,
            Err(err) => Some(error(Value::Null, -32700, &format!("Not JSON: {err}"))),
        };
        if let Some(reply) = reply {
            stdout.write_all(format!("{reply}\n").as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}

/// The answer to one message, or none for a notification.
async fn handle(api: &Api, message: &Value) -> Option<Value> {
    let id = message.get("id").cloned()?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match message["method"].as_str().unwrap_or_default() {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = PROTOCOL_VERSIONS.iter().find(|known| **known == asked).unwrap_or(&PROTOCOL_VERSIONS[0]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "dm-admin", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default();
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match call(api, name, &arguments).await {
                Ok(text) => json!({ "content": [{ "type": "text", "text": cut(text) }] }),
                Err(err) => json!({ "content": [{ "type": "text", "text": format!("{err:#}") }], "isError": true }),
            }
        }
        other => return Some(error(id, -32601, &format!("No method {other}."))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn cut(text: String) -> String {
    if text.chars().count() <= MAX_TEXT_CHARS {
        return text;
    }
    let kept: String = text.chars().take(MAX_TEXT_CHARS).collect();
    format!("{kept}\n… (cut at {MAX_TEXT_CHARS} characters)")
}

/// A tool's definition: its name, what it's for, its arguments, and whether it
/// only reads or changes something people will notice.
fn tool(name: &str, description: &str, properties: Value, required: &[&str], changes: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": { "type": "object", "properties": properties, "required": required },
        "annotations": if changes {
            json!({ "readOnlyHint": false, "destructiveHint": true, "idempotentHint": true, "openWorldHint": false })
        } else {
            json!({ "readOnlyHint": true, "openWorldHint": false })
        },
    })
}

fn tools() -> Vec<Value> {
    let slug = json!({ "type": "string", "description": "The game's slug, as in its /g/{slug} address." });
    let user_id = json!({ "type": "integer", "description": "The player's account number." });
    vec![
        tool(
            "usage",
            "Totals (players, games, rounds, spend), each of the last 30 days (UTC) that had any, and the server's model and spending limits.",
            json!({}),
            &[],
            false,
        ),
        tool(
            "list_games",
            "Games, most recently played first, with their owner, round, players and what they've cost.",
            json!({
                "status": { "type": "string", "enum": ["lobby", "active", "over"], "description": "Only games in this state: gathering players, playing, or finished." },
                "limit": { "type": "integer", "description": "At most this many (default 100, up to 500)." },
            }),
            &[],
            false,
        ),
        tool(
            "get_game",
            "One game whole: its party with their accounts and characters, its rounds and their cost, what's waiting, bans, the world (unfogged) and the DM's private notes.",
            json!({ "slug": slug }),
            &["slug"],
            false,
        ),
        tool(
            "game_log",
            "A game's log. Without a round: each round logged, with what it cost and whether it was played. With a round: everything logged for it, in order: the prompt Claude was given, each request and response (thinking, narration and tool calls), each tool call's result, the cost, and events. The system prompt and request bodies are left out unless `full` is set.",
            json!({
                "slug": slug,
                "round": { "type": "integer", "description": "The round to show whole." },
                "full": { "type": "boolean", "description": "Include the system prompt and each request's messages (long)." },
            }),
            &["slug"],
            false,
        ),
        tool(
            "list_players",
            "Players, newest first: email, name, when they joined and were last seen, their games, actions, chat messages, devices, spend, and whether they're turned off or an admin.",
            json!({
                "search": { "type": "string", "description": "Only players whose email or name contains this (any case)." },
                "limit": { "type": "integer", "description": "At most this many (default 50)." },
            }),
            &[],
            false,
        ),
        tool(
            "get_player",
            "One player whole: account, spend, sessions, notification devices, games, and the games they're banned from.",
            json!({ "user_id": user_id }),
            &["user_id"],
            false,
        ),
        tool("end_game", "Ends a game for everyone in it, as its owner's End game would. It can't be restarted.", json!({ "slug": slug }), &["slug"], true),
        tool(
            "remove_player",
            "Takes a player out of a game, with their character, and bans them from rejoining it. Never the game's owner.",
            json!({ "slug": slug, "user_id": user_id }),
            &["slug", "user_id"],
            true,
        ),
        tool("unban_player", "Lets a removed player join a game again.", json!({ "slug": slug, "user_id": user_id }), &["slug", "user_id"], true),
        tool(
            "set_account_disabled",
            "Turns an account off (signing it out everywhere and stopping it signing in) or back on. Not your own.",
            json!({ "user_id": user_id, "disabled": { "type": "boolean", "description": "True to turn it off, false to turn it back on." } }),
            &["user_id", "disabled"],
            true,
        ),
        tool("health", "Whether the server is up, and how quickly it answers.", json!({}), &[], false),
        tool(
            "server_status",
            "How the server is doing now: its release and uptime, the database's size, Claude spend against the server's limit, rate limiting, rounds being played, games paused and why, rounds waiting on a timer, who's online in which games, rate limits players have hit, and how many warnings and errors in the last hour.",
            json!({}),
            &[],
            false,
        ),
        tool(
            "recent_errors",
            "The server's latest warnings and errors, newest first, kept in memory since it last started: failed rounds, Claude API errors, email failures and the like.",
            json!({
                "errors_only": { "type": "boolean", "description": "Leave out warnings." },
                "minutes": { "type": "integer", "description": "Only those from the last this many minutes." },
                "limit": { "type": "integer", "description": "At most this many (default 100, up to 500)." },
            }),
            &[],
            false,
        ),
        tool(
            "get_limits",
            "The settings admins can change while the server runs (model, effort, cost_limit_usd for the whole server, game_cost_limit_usd, user_daily_cost_usd, max_active_games, max_games_per_user): their values now, the environment's, and which have been changed from it.",
            json!({}),
            &[],
            false,
        ),
        tool(
            "set_limits",
            "Changes settings at once, without a restart, and keeps them across restarts: model, quiet_model (a cheaper model for quiet rounds, not openings or fights, like claude-sonnet-5-5, or null to use model for every round), effort (low, medium, high, xhigh, max, or null for the default), cost_limit_usd (the whole server's spend, for all time, at which every game pauses), game_cost_limit_usd (one game's), user_daily_cost_usd (what one person's games may spend in a day), max_active_games, max_games_per_user. Dollar limits take null or 0 for none. `reset` sets settings back to the environment's. Checked whole: if any value is wrong, nothing changes.",
            json!({
                "set": { "type": "object", "description": "Settings to change, by name, like {\"cost_limit_usd\": 50}." },
                "reset": { "type": "array", "items": { "type": "string" }, "description": "Settings to set back to the environment's." },
            }),
            &[],
            true,
        ),
        tool(
            "audit_log",
            "What admins have done, newest first: who, how (the admin page, or which API token), what, to what, and the details (for settings, the values before and after).",
            json!({
                "limit": { "type": "integer", "description": "At most this many (default 50, up to 500)." },
                "before": { "type": "integer", "description": "Only entries older than this entry ID, for the next page." },
            }),
            &[],
            false,
        ),
        tool(
            "play_round",
            "Plays a game's waiting round now, or retries one that failed or paused. Says why if it can't: nothing waiting, a budget reached, a rate limit.",
            json!({ "slug": slug }),
            &["slug"],
            true,
        ),
        tool(
            "set_game_budget",
            "Sets one game's own spending limit for the DM, over the server's per-game one, so a long campaign doesn't pause. null goes back to the server's.",
            json!({ "slug": slug, "cost_limit_usd": { "type": ["number", "null"], "description": "Dollars, or null for the server's." } }),
            &["slug", "cost_limit_usd"],
            true,
        ),
        tool(
            "fix_world",
            "Changes a game's world between rounds through the same checked changes the DM makes (update_state's ops: move, set_hp, remove, add, give, take, set_tile, set_quest, set_notes, set_initiative and the rest), all or none. Use it to move someone out of a wall, heal a character, or take out a stuck monster. The party sees the new world at once.",
            json!({ "slug": slug, "changes": { "type": "array", "items": { "type": "object" }, "description": "Like [{\"op\": \"move\", \"id\": \"alice\", \"x\": 3, \"y\": 4}]." } }),
            &["slug", "changes"],
            true,
        ),
        tool(
            "rewind",
            "Undoes a game's rounds from `round` (numbered from 0, as game_log numbers them) on, putting the world back as it was before it, when the DM went wrong. Waiting actions are dropped. Only rounds played since the world was kept with each can be undone.",
            json!({ "slug": slug, "round": { "type": "integer", "description": "The first round to undo." } }),
            &["slug", "round"],
            true,
        ),
        tool(
            "round_stats",
            "Every attempt at a game's rounds in numbers: model, cost, input, output and cache tokens, requests, how long it took, refused tool calls, and issues the checks found (creatures with no look, an unnamed map, someone in a wall).",
            json!({ "slug": slug }),
            &["slug"],
            false,
        ),
        tool(
            "outliers",
            "Rounds across every game that stand out, over the last `days`: the dearest, the slowest, those that failed, and those with refused tool calls or issues found, with totals (attempts, spend, average cost and time, the share of input read from the cache). The quickest way to a prompt problem.",
            json!({
                "days": { "type": "integer", "description": "How far back (default 7)." },
                "limit": { "type": "integer", "description": "At most this many in each list (default 10)." },
            }),
            &[],
            false,
        ),
        tool(
            "announce",
            "Shows a notice from the people who run the server to everyone with a game open, at once: one game, or every game being played (for example before maintenance).",
            json!({
                "text": { "type": "string", "description": "Up to 300 characters." },
                "slug": { "type": "string", "description": "One game; leave it out for every game being played." },
            }),
            &["text"],
            true,
        ),
        tool(
            "set_player_budget",
            "Sets what the games one player owns may spend on the DM in a day, higher or lower than everyone's. null goes back to the server's.",
            json!({ "user_id": user_id, "daily_cost_usd": { "type": ["number", "null"], "description": "Dollars a day, or null for the server's." } }),
            &["user_id", "daily_cost_usd"],
            true,
        ),
        tool(
            "sign_out_everywhere",
            "Ends every session a player has, signing them out on all their devices. Their account stays on, and they can sign in again.",
            json!({ "user_id": user_id }),
            &["user_id"],
            true,
        ),
    ]
}

/// Runs a tool, returning what to show Claude.
async fn call(api: &Api, name: &str, arguments: &Value) -> Result<String> {
    let text = |key: &str| arguments[key].as_str().map(str::to_string).with_context(|| format!("`{key}` is needed."));
    let number = |key: &str| arguments[key].as_i64().with_context(|| format!("`{key}` is needed, as a number."));
    let slug = || text("slug").map(|slug| slug.trim_matches('/').to_string());
    let answer = match name {
        "usage" => {
            let mut overview = api.get("/api/admin").await?;
            if let Some(object) = overview.as_object_mut() {
                object.remove("recent_games");
                // Days with nothing in them are left out, as on the admin page.
                if let Some(days) = object.get_mut("days").and_then(Value::as_array_mut) {
                    days.retain(|day| ["users", "games", "rounds", "cost_usd"].iter().any(|key| day[key].as_f64().is_some_and(|value| value > 0.0)));
                }
            }
            overview
        }
        "list_games" => {
            let mut path = format!("/api/admin/games?limit={}", arguments["limit"].as_i64().unwrap_or(100).clamp(1, 500));
            if let Some(status) = arguments["status"].as_str() {
                path.push_str(&format!("&status={status}"));
            }
            api.get(&path).await?
        }
        "get_game" => api.get(&format!("/api/admin/games/{}", slug()?)).await?,
        "game_log" => {
            let slug = slug()?;
            match arguments["round"].as_i64() {
                None => api.get(&format!("/api/admin/games/{slug}/log")).await?,
                Some(round) => {
                    let mut log = api.get(&format!("/api/admin/games/{slug}/log?round={round}")).await?;
                    if !arguments["full"].as_bool().unwrap_or(false) {
                        shorten_log(&mut log);
                    }
                    log
                }
            }
        }
        "list_players" => {
            let all = api.get("/api/admin/users").await?;
            let search = arguments["search"].as_str().unwrap_or_default().to_lowercase();
            let limit = arguments["limit"].as_u64().unwrap_or(50) as usize;
            let users: Vec<&Value> = all["users"]
                .as_array()
                .map(|users| users.iter().filter(|user| search.is_empty() || matches(user, &search)).take(limit).collect())
                .unwrap_or_default();
            json!({ "users": users, "total": all["users"].as_array().map_or(0, Vec::len) })
        }
        "get_player" => api.get(&format!("/api/admin/users/{}", number("user_id")?)).await?,
        "end_game" => {
            let slug = slug()?;
            api.post(&format!("/api/admin/games/{slug}/end"), json!({})).await?;
            json!({ "ended": slug })
        }
        "remove_player" => {
            let (slug, user) = (slug()?, number("user_id")?);
            api.post(&format!("/api/admin/games/{slug}/members/{user}/remove"), json!({})).await?;
            json!({ "removed": user, "from": slug, "banned": true })
        }
        "unban_player" => {
            let (slug, user) = (slug()?, number("user_id")?);
            api.post(&format!("/api/admin/games/{slug}/bans/{user}/remove"), json!({})).await?;
            json!({ "unbanned": user, "from": slug })
        }
        "set_account_disabled" => {
            let user = number("user_id")?;
            let disabled = arguments["disabled"].as_bool().context("`disabled` is needed, as true or false.")?;
            api.post(&format!("/api/admin/users/{user}/disabled"), json!({ "disabled": disabled })).await?
        }
        "health" => {
            let started = std::time::Instant::now();
            let ms = |started: std::time::Instant| started.elapsed().as_millis();
            match api.http.get(format!("{}/health", api.base)).send().await {
                Ok(response) => json!({ "url": api.base, "up": response.status().is_success(), "status": response.status().as_u16(), "ms": ms(started) }),
                Err(err) => json!({ "url": api.base, "up": false, "error": err.to_string(), "ms": ms(started) }),
            }
        }
        "server_status" => api.get("/api/admin/status").await?,
        "recent_errors" => {
            let mut path = format!("/api/admin/errors?limit={}", arguments["limit"].as_i64().unwrap_or(100).clamp(1, 500));
            if arguments["errors_only"].as_bool().unwrap_or(false) {
                path.push_str("&errors_only=true");
            }
            if let Some(minutes) = arguments["minutes"].as_i64() {
                path.push_str(&format!("&minutes={}", minutes.max(0)));
            }
            api.get(&path).await?
        }
        "get_limits" => api.get("/api/admin/settings").await?,
        "set_limits" => {
            let set = arguments.get("set").cloned().unwrap_or_else(|| json!({}));
            let reset = arguments.get("reset").cloned().unwrap_or_else(|| json!([]));
            if !set.is_object() || !reset.is_array() {
                bail!("`set` should be an object of settings and their values, and `reset` a list of setting names.");
            }
            api.post("/api/admin/settings", json!({ "set": set, "reset": reset })).await?
        }
        "audit_log" => {
            let mut path = format!("/api/admin/audit?limit={}", arguments["limit"].as_i64().unwrap_or(50).clamp(1, 500));
            if let Some(before) = arguments["before"].as_i64() {
                path.push_str(&format!("&before={before}"));
            }
            api.get(&path).await?
        }
        "play_round" => api.post(&format!("/api/admin/games/{}/play", slug()?), json!({})).await?,
        "set_game_budget" => api.post(&format!("/api/admin/games/{}/budget", slug()?), json!({ "cost_limit_usd": arguments["cost_limit_usd"] })).await?,
        "fix_world" => {
            let changes = arguments.get("changes").filter(|changes| changes.is_array()).cloned().context("`changes` is needed, as a list of changes.")?;
            let mut answer = api.post(&format!("/api/admin/games/{}/world", slug()?), json!({ "changes": changes })).await?;
            // The whole world is long: what changed is in the changes asked for.
            if let Some(world) = answer.get_mut("world") {
                *world = json!({ "entities": world["entities"], "quest": world["quest"], "initiative": world["initiative"] });
            }
            answer
        }
        "rewind" => api.post(&format!("/api/admin/games/{}/rewind", slug()?), json!({ "round": number("round")? })).await?,
        "round_stats" => api.get(&format!("/api/admin/games/{}/stats", slug()?)).await?,
        "outliers" => {
            let days = arguments["days"].as_i64().unwrap_or(7).clamp(1, 365);
            let limit = arguments["limit"].as_i64().unwrap_or(10).clamp(1, 100);
            api.get(&format!("/api/admin/outliers?days={days}&limit={limit}")).await?
        }
        "announce" => {
            let mut body = json!({ "text": text("text")? });
            if let Ok(slug) = slug() {
                body["slug"] = json!(slug);
            }
            api.post("/api/admin/announce", body).await?
        }
        "set_player_budget" => api.post(&format!("/api/admin/users/{}/budget", number("user_id")?), json!({ "daily_cost_usd": arguments["daily_cost_usd"] })).await?,
        "sign_out_everywhere" => api.post(&format!("/api/admin/users/{}/sign-out", number("user_id")?), json!({})).await?,
        other => bail!("There's no tool called {other}."),
    };
    Ok(serde_json::to_string_pretty(&answer)?)
}

fn matches(user: &Value, search: &str) -> bool {
    ["email", "name"].iter().any(|key| user[key].as_str().is_some_and(|value| value.to_lowercase().contains(search)))
}

/// Leaves the long, repeated parts out of a round's log: the system prompt (the
/// same every round) and each request's messages (the prompt and earlier turns
/// again), keeping their sizes so it's clear what was left out.
fn shorten_log(log: &mut Value) {
    let Some(entries) = log["entries"].as_array_mut() else { return };
    for entry in entries {
        let kind = entry["kind"].as_str().unwrap_or_default().to_string();
        let data = &mut entry["data"];
        match Some(kind.as_str()) {
            Some("prompt") => {
                if let Some(system) = data["system"].as_str() {
                    data["system"] = json!(format!("(the system prompt, {} characters: ask with full to see it)", system.chars().count()));
                }
            }
            Some("api") => {
                if let Some(request) = data.get_mut("request").and_then(Value::as_object_mut) {
                    let messages = request.get("messages").and_then(Value::as_array).map_or(0, Vec::len);
                    let tools = request.get("tools").and_then(Value::as_array).map_or(0, Vec::len);
                    data["request"] = json!(format!("({messages} messages and {tools} tools: ask with full to see them)"));
                }
            }
            _ => {}
        }
    }
}

/// The admin API, called with the token.
struct Api {
    http: reqwest::Client,
    base: String,
    token: Option<String>,
}

impl Api {
    fn from_env() -> Result<Self> {
        let base = std::env::var("DM_URL").ok().filter(|url| !url.trim().is_empty()).unwrap_or_else(|| DEFAULT_URL.to_string());
        let token = std::env::var("DM_ADMIN_TOKEN").ok().map(|token| token.trim().to_string()).filter(|token| !token.is_empty());
        let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).user_agent(concat!("dm-mcp/", env!("CARGO_PKG_VERSION"))).build()?;
        Ok(Self { http, base: base.trim_end_matches('/').to_string(), token })
    }

    fn token(&self) -> Result<&str> {
        self.token.as_deref().context("DM_ADMIN_TOKEN isn't set. Make a token on the admin page (API tokens) and set it where this server is configured.")
    }

    async fn get(&self, path: &str) -> Result<Value> {
        let request = self.http.get(format!("{}{path}", self.base)).bearer_auth(self.token()?);
        Self::read(request.send().await.with_context(|| format!("Couldn't reach {}.", self.base))?).await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value> {
        let request = self.http.post(format!("{}{path}", self.base)).bearer_auth(self.token()?).json(&body);
        Self::read(request.send().await.with_context(|| format!("Couldn't reach {}.", self.base))?).await
    }

    async fn read(response: reqwest::Response) -> Result<Value> {
        let status = response.status();
        let text = response.text().await?;
        let body: Value = if text.is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap_or(Value::String(text)) };
        if status.is_success() {
            return Ok(body);
        }
        let message = body["error"].as_str().map(str::to_string).unwrap_or_else(|| body.to_string());
        if status == reqwest::StatusCode::NOT_FOUND {
            bail!("Not found ({message}). Either it doesn't exist, or the token isn't an admin's: it may be revoked, or its owner no longer in the admins file.");
        }
        bail!("The server said {status}: {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn answers_the_handshake_and_lists_its_tools() {
        let api = Api { http: reqwest::Client::new(), base: "http://127.0.0.1:9".to_string(), token: None };
        let init = handle(&api, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}})).await.unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "dm-admin");
        assert!(handle(&api, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await.is_none());
        let list = handle(&api, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).await.unwrap();
        let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert!(names.contains(&"end_game") && names.contains(&"usage"), "{names:?}");
        let unknown = handle(&api, &json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list"})).await.unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        // Without a token, tools say how to get one rather than failing obscurely.
        let call = handle(&api, &json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "usage"}})).await.unwrap();
        assert_eq!(call["result"]["isError"], true);
        assert!(call["result"]["content"][0]["text"].as_str().unwrap().contains("DM_ADMIN_TOKEN"));
    }

    #[test]
    fn shortens_a_rounds_log() {
        let mut log = json!({"entries": [
            {"kind": "prompt", "data": {"system": "long rules", "user": "round 3"}},
            {"kind": "api", "data": {"request": {"messages": [1, 2], "tools": [1]}, "response": {"content": []}}},
        ]});
        shorten_log(&mut log);
        assert_eq!(log["entries"][0]["data"]["user"], "round 3");
        assert!(log["entries"][0]["data"]["system"].as_str().unwrap().contains("10 characters"));
        assert!(log["entries"][1]["data"]["request"].as_str().unwrap().contains("2 messages and 1 tools"));
        assert!(log["entries"][1]["data"]["response"].is_object());
    }
}
