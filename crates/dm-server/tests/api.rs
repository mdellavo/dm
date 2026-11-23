//! The API end to end, against a fake Claude: two players sign in by email, one
//! makes a game and invites the other, and they play rounds, following along by
//! long polling and server-sent events.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use dm_claude::{Client as Anthropic, Config as ClaudeConfig};
use dm_server::config::Config;
use dm_server::db::Database;
use dm_server::mail::Outbox;
use dm_server::{AppState, router};
use futures_util::StreamExt;
use reqwest::StatusCode;
use serde_json::{Value, json};

type Seen = Arc<Mutex<Vec<Value>>>;

/// Plays every round in one response: a roll, a change, and the ending. The
/// opening also draws the map.
async fn fake_claude() -> (Anthropic, Seen) {
    async fn messages(State(seen): State<Seen>, Json(body): Json<Value>) -> axum::response::Response {
        use axum::response::IntoResponse;
        // The prompt comes as text, or as blocks: the part cached across rounds, then the rest.
        let content = &body["messages"][0]["content"];
        let user = content.as_str().map(str::to_string).unwrap_or_else(|| content.as_array().into_iter().flatten().filter_map(|block| block["text"].as_str()).collect());
        let streamed = body["stream"] == true;
        seen.lock().unwrap().push(body);
        let changes = if user.contains("This is the opening") {
            json!([
                {"op": "set_map", "rows": ["TTTTTTTT", "T....c#.", "T.,,..#.", "~~....#."]},
                // Behind a wall, so out of the party's sight.
                {"op": "add", "id": "bat", "kind": "monster", "name": "Bat", "x": 7, "y": 2, "hp": 2},
                {"op": "move", "id": "alice", "x": 1, "y": 1},
                {"op": "move", "id": "bob", "x": 2, "y": 1},
                {"op": "set_quest", "quest": "Find the glow"},
                {"op": "describe", "id": "alice", "description": "A tall ranger with a patched cloak."},
                {"op": "give", "id": "alice", "item": "Torch", "description": "Pitch-soaked rags on an ash handle."},
            ])
        } else {
            json!([{"op": "set_quest", "quest": "Go deeper"}])
        };
        let message = json!({
            "id": "msg", "type": "message", "role": "assistant", "model": "claude-opus-5-5", "stop_reason": "tool_use", "stop_sequence": null,
            "usage": {"input_tokens": 100, "output_tokens": 100},
            "content": [
                {"type": "tool_use", "id": "a", "name": "roll_dice", "input": {"dice": "1d20", "reason": "Luck"}},
                {"type": "tool_use", "id": "b", "name": "update_state", "input": {"changes": changes}},
                {"type": "tool_use", "id": "c", "name": "end_round", "input": {"narration": "The cave **glows**.", "summary": "the party looked around", "suggestions": ["Follow the glow", "  "], "effects": [{"from": "alice", "to": "bob", "kind": "arrow", "missed": true}, {"from": "alice", "to": "nobody", "kind": "fire"}], "speech": [{"id": "bob", "line": "Wait for me!"}, {"id": "nobody", "line": "Boo"}]}},
            ],
        });
        if !streamed {
            return Json(message).into_response();
        }
        // Streamed a few characters at a time. A round played for "I look closer"
        // is streamed slowly, so drafts of it go out while it's written.
        let events = dm_claude::stream::as_events(&message, 6);
        let pause = Duration::from_millis(if user.contains("I look closer") { 15 } else { 0 });
        let body = async_stream::stream! {
            for event in events {
                tokio::time::sleep(pause).await;
                yield Ok::<_, std::convert::Infallible>(event);
            }
        };
        ([("content-type", "text/event-stream")], axum::body::Body::from_stream(body)).into_response()
    }
    let seen: Seen = Arc::default();
    let app = Router::new().route("/v1/messages", post(messages)).with_state(Arc::clone(&seen));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let base_url = format!("http://127.0.0.1:{port}/").parse().unwrap();
    (Anthropic::new(ClaudeConfig::new("test-key").unwrap().with_base_url(base_url)), seen)
}

struct Server {
    base: String,
    outbox: Arc<Outbox>,
    claude: Seen,
    state: AppState,
}

async fn serve() -> Server {
    serve_with(|_| {}).await
}

/// A server with settings changed by `adjust`.
/// The round prompt in a request to Claude: its cached part and the rest, together.
fn prompt_of(request: &Value) -> String {
    let content = &request["messages"][0]["content"];
    content.as_str().map(str::to_string).unwrap_or_else(|| content.as_array().into_iter().flatten().filter_map(|block| block["text"].as_str()).collect())
}

async fn serve_with(adjust: impl FnOnce(&mut Config)) -> Server {
    let (anthropic, claude) = fake_claude().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let base = format!("http://{address}");
    // A folder per server: tests run at once, and one rewriting a shared index.html
    // could cut off another's read of it.
    static SERVERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = SERVERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let web_dir = std::env::temp_dir().join(format!("dm-web-test-{}-{n}", std::process::id()));
    let mut config = Config {
        listen: address,
        database: "unused".into(),
        public_url: base.clone(),
        model: "claude-opus-5-5".to_string(),
        effort: None,
        cost_limit_usd: None,
        game_cost_limit_usd: None,
        user_daily_cost_usd: None,
        round_timeout: Duration::from_secs(1),
        max_active_games: 10,
        max_games_per_user: 2,
        web_dir: Some(web_dir.clone()),
        prompts_dir: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../../prompts").into()),
        admins_file: None,
        mail: "log".to_string(),
        mail_from: None,
        trust_proxy: false,
        google: None,
        vapid_private_key: None,
        vapid_subject: None,
        push_any_endpoint: false,
    };
    adjust(&mut config);
    std::fs::create_dir_all(&web_dir).unwrap();
    std::fs::write(web_dir.join("index.html"), "<!doctype html><title>app</title>").unwrap();
    let outbox = Arc::new(Outbox::default());
    let state = AppState::new(config, Database::open_in_memory().unwrap(), outbox.clone(), Some(anthropic)).unwrap();
    state.tables.retry_paused(Duration::from_millis(100));
    let app = router(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Server { base, outbox, claude, state }
}

/// One player's browser: the session cookie it was given, sent back each time.
struct Player {
    http: reqwest::Client,
    base: String,
    cookie: String,
}

impl Player {
    async fn send(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut request = self.http.request(method, format!("{}{path}", self.base)).header("cookie", &self.cookie);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        let text = response.text().await.unwrap();
        (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.send(reqwest::Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(reqwest::Method::POST, path, Some(body)).await
    }

    /// Long polls until an event of `kind` arrives, returning it and the last number seen.
    async fn wait_for(&self, slug: &str, kind: &str, mut after: i64) -> (Value, i64) {
        for _ in 0..20 {
            let (status, body) = self.get(&format!("/api/games/{slug}/poll?after={after}")).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            for event in body["events"].as_array().unwrap() {
                after = event["seq"].as_i64().unwrap();
                if event["kind"] == kind {
                    return (event.clone(), after);
                }
            }
        }
        panic!("no {kind} event");
    }
}

/// Signs in: by the emailed code, or by the link's token.
async fn sign_in(server: &Server, email: &str, name: Option<&str>, by_link: bool) -> Player {
    let http = reqwest::Client::new();
    let response = http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": email})).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let body = {
        let sent = server.outbox.sent.lock().unwrap();
        let email = sent.iter().rev().find(|sent| sent.to == email).unwrap();
        email.body.clone()
    };
    let token = body.split("token=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    let code = body.split("code: ").nth(1).unwrap()[..6].to_string();
    let verify = if by_link { json!({"token": token}) } else { json!({"email": email.to_uppercase(), "code": code}) };
    let response = http.post(format!("{}/api/auth/verify", server.base)).json(&verify).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
    assert!(response.headers()["set-cookie"].to_str().unwrap().contains("HttpOnly"));
    let player = Player { http, base: server.base.clone(), cookie };
    // Each link and code works once.
    let again = player.http.post(format!("{}/api/auth/verify", server.base)).json(&verify).send().await.unwrap();
    assert_eq!(again.status(), StatusCode::BAD_REQUEST);
    if let Some(name) = name {
        let (status, me) = player.send(reqwest::Method::PATCH, "/api/me", Some(json!({"display_name": format!("  {name} ")}))).await;
        assert_eq!((status, me["display_name"].as_str()), (StatusCode::OK, Some(name)));
    }
    player
}

#[tokio::test]
async fn serves_the_app_for_its_own_paths_and_json_for_the_api() {
    let server = serve().await;
    for path in ["/", "/g/some-game", "/login?token=abc", "/watch/abc"] {
        let response = reqwest::get(format!("{}{path}", server.base)).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert!(response.text().await.unwrap().contains("<title>app</title>"), "{path}");
    }
    let missing = reqwest::get(format!("{}/api/nothing", server.base)).await.unwrap();
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert!(missing.text().await.unwrap().contains("error"));
}

#[tokio::test]
async fn sign_in_with_a_wrong_code_runs_out_of_tries() {
    let server = serve().await;
    let http = reqwest::Client::new();
    http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": "eve@example.com"})).send().await.unwrap();
    let real = server.outbox.sent.lock().unwrap()[0].body.split("code: ").nth(1).unwrap()[..6].to_string();
    let wrong = if real == "000000" { "111111" } else { "000000" };
    for _ in 0..5 {
        let response = http.post(format!("{}/api/auth/verify", server.base)).json(&json!({"email": "eve@example.com", "code": wrong})).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
    let response = http.post(format!("{}/api/auth/verify", server.base)).json(&json!({"email": "eve@example.com", "code": real})).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST, "five wrong codes use up the sign-in");

    let response = http.get(format!("{}/api/me", server.base)).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let bad = http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": "nope"})).send().await.unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    for _ in 0..4 {
        http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": "eve@example.com"})).send().await.unwrap();
    }
    let flood = http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": "eve@example.com"})).send().await.unwrap();
    assert_eq!(flood.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_party_gathers_and_plays() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", None, false).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), true).await;

    // A name is needed before making a game.
    let (status, _) = alice.post("/api/games", json!({"premise": "you found a cave"})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    alice.send(reqwest::Method::PATCH, "/api/me", Some(json!({"display_name": "Alice"}))).await;
    let (status, game) = alice.post("/api/games", json!({"premise": "you found a cave"})).await;
    assert_eq!(status, StatusCode::CREATED, "{game}");
    let slug = game["slug"].as_str().unwrap().to_string();
    assert_eq!((game["status"].as_str(), game["me"]["role"].as_str()), (Some("lobby"), Some("owner")));

    // With the link but no invite, Bob sees only the lobby, and can't follow along.
    let (_, lobby) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!((lobby["member"].as_bool(), lobby["party"].clone()), (Some(false), json!(["Alice"])));
    assert!(lobby.get("state").is_none());
    assert_eq!(bob.get(&format!("/api/games/{slug}/poll")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.post(&format!("/api/games/{slug}/join"), json!({"invite": "guess"})).await.0, StatusCode::FORBIDDEN);

    let (status, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({"uses": 1})).await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(invite["url"].as_str().unwrap().ends_with(&format!("/g/{slug}?invite={}", invite["token"].as_str().unwrap())));
    let (status, joined) = bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;
    assert_eq!((status, joined["me"]["entity_id"].as_str()), (StatusCode::OK, Some("bob")), "{joined}");

    // Only the owner starts it, and the opening plays straight away.
    assert_eq!(bob.post(&format!("/api/games/{slug}/start"), json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(alice.post(&format!("/api/games/{slug}/start"), json!({})).await.0, StatusCode::NO_CONTENT);
    let (opening, seq) = bob.wait_for(&slug, "round_played", 0).await;
    assert_eq!(opening["payload"]["round"]["narration"], "The cave **glows**.");
    assert_eq!(opening["payload"]["state"]["quest"], "Find the glow");
    // Fog of war: the bat behind the wall isn't sent to the party, nor the ground past it.
    let seen: Vec<&str> = opening["payload"]["state"]["entities"].as_array().unwrap().iter().map(|entity| entity["id"].as_str().unwrap()).collect();
    assert!(!seen.contains(&"bat"), "{seen:?}");
    assert_eq!(opening["payload"]["state"]["rows"][2], "T.,,..# ");
    // Descriptions reach the party with the world, for pointing at things.
    let alice_on_map = opening["payload"]["state"]["entities"].as_array().unwrap().iter().find(|entity| entity["id"] == "alice").unwrap().clone();
    assert_eq!(alice_on_map["description"], "A tall ranger with a patched cloak.");
    assert_eq!(opening["payload"]["state"]["item_descriptions"]["torch"], "Pitch-soaked rags on an ash handle.");
    // Each roll reaches the party with its dice, so the page can draw them.
    let roll = &opening["payload"]["round"]["rolls"][0];
    assert_eq!((roll["reason"].as_str(), roll["sides"].as_u64(), roll["faces"].as_array().map(Vec::len)), (Some("Luck"), Some(20), Some(1)));
    assert_eq!(roll["total"], roll["faces"][0]);
    assert!(prompt_of(&server.claude.lock().unwrap()[0]).contains("- Bob, whose character is \"bob\""));

    // Both players are here, so the round plays as soon as both have acted.
    assert_eq!(alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I light a torch"})).await.0, StatusCode::ACCEPTED);
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["pending"][0]["name"], "Alice");
    assert_eq!(bob.post(&format!("/api/games/{slug}/actions"), json!({"text": "I follow"})).await.0, StatusCode::ACCEPTED);
    let (round, _) = alice.wait_for(&slug, "round_played", seq).await;
    assert_eq!(round["payload"]["round"]["round"], 1);
    assert_eq!(round["payload"]["round"]["actions"].as_array().unwrap().len(), 2);
    let prompt = prompt_of(server.claude.lock().unwrap().last().unwrap());
    assert!(prompt.contains("[Alice] I light a torch\n[Bob] I follow\n"), "{prompt}");

    // The game, as either player sees it now.
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!((game["round"].as_u64(), game["state"]["quest"].as_str()), (Some(2), Some("Go deeper")));
    assert_eq!(game["rounds"].as_array().unwrap().len(), 2);
    assert_eq!(game["rounds"][1]["suggestions"], json!(["Follow the glow"]), "what the DM suggested comes with the round");
    assert_eq!(game["rounds"][1]["effects"], json!([{"from": "alice", "to": "bob", "kind": "arrow", "missed": true}]), "and what flew, between things on the map");
    assert_eq!(game["rounds"][1]["speech"], json!([{"id": "bob", "line": "Wait for me!"}]), "and what was said, by things on the map");
    assert!(game["pending"].as_array().unwrap().is_empty());
    let (_, list) = bob.get("/api/games").await;
    assert_eq!(list["games"][0]["role"], "player");

    // The log is the owner's.
    assert_eq!(bob.get(&format!("/api/games/{slug}/log")).await.0, StatusCode::FORBIDDEN);
    let (status, log) = alice.get(&format!("/api/games/{slug}/log")).await;
    assert_eq!(status, StatusCode::OK);
    let kinds: Vec<String> = log.as_str().unwrap().lines().map(|line| serde_json::from_str::<Value>(line).unwrap()["kind"].as_str().unwrap().to_string()).collect();
    for kind in ["start", "joined", "started", "prompt", "api", "tool", "round", "state", "action"] {
        assert!(kinds.iter().any(|seen| seen == kind), "no {kind} in {kinds:?}");
    }

    // A change sent from another site is refused.
    let response = alice
        .http
        .post(format!("{}/api/games/{slug}/go", server.base))
        .header("cookie", &alice.cookie)
        .header("origin", "https://evil.example")
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(alice.post(&format!("/api/games/{slug}/go"), json!({})).await.0, StatusCode::CONFLICT, "nobody has acted");

    // Ending it: only the owner, and then nobody can act.
    assert_eq!(bob.post(&format!("/api/games/{slug}/end"), json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(alice.post(&format!("/api/games/{slug}/end"), json!({})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(bob.post(&format!("/api/games/{slug}/actions"), json!({"text": "hello?"})).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_lone_action_plays_after_the_timeout_and_streams_as_events() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, game) = alice.post("/api/games", json!({"premise": "a haunted mill"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    let (_, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;
    alice.post(&format!("/api/games/{slug}/start"), json!({})).await;
    let (_, seq) = alice.wait_for(&slug, "round_played", 0).await;

    // Bob has the game open as an event stream, from just after the opening.
    let response = bob
        .http
        .get(format!("{}/api/games/{slug}/events", server.base))
        .header("cookie", &bob.cookie)
        .header("last-event-id", seq.to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.headers()["content-type"], "text/event-stream");
    let mut stream = response.bytes_stream();
    let mut received = String::new();
    let mut next_data = async |received: &mut String| -> Value {
        loop {
            if let Some(end) = received.find("\n\n") {
                let block: String = received.drain(..end + 2).collect();
                if let Some(data) = block.lines().find_map(|line| line.strip_prefix("data: ")) {
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let chunk = tokio::time::timeout(Duration::from_secs(10), stream.next()).await.unwrap().unwrap().unwrap();
            received.push_str(&String::from_utf8_lossy(&chunk));
        }
    };
    // Alice counts as here too, from her long polling.
    let presence = next_data(&mut received).await;
    assert_eq!((presence["kind"].as_str(), presence["payload"]["online"].clone()), (Some("presence"), json!([1, 2])));

    // Bob is here but doesn't act, so Alice's action waits for the timeout.
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I knock"})).await;
    let mut kinds = Vec::new();
    while !kinds.contains(&"round_played".to_string()) {
        let event = next_data(&mut received).await;
        // Presence and drafts of the round aren't stored, so they aren't numbered.
        if event["kind"] == "presence" || event["kind"] == "narrating" {
            continue;
        }
        assert!(event["seq"].as_i64().unwrap() > seq, "nothing from before the stream's start");
        {
            kinds.push(event["kind"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(kinds, ["action", "round_timer", "round_started", "round_played"], "the page is told when the round will play by itself");
}

#[tokio::test]
async fn a_round_is_shown_as_it_is_written() {
    let server = serve().await;
    let (alice, slug, seq) = started_game(&server).await;
    let response = alice.http.get(format!("{}/api/games/{slug}/events?after={seq}", server.base)).header("cookie", &alice.cookie).send().await.unwrap();
    let mut stream = response.bytes_stream();
    let mut received = String::new();
    let mut next_data = async |received: &mut String| -> Value {
        loop {
            if let Some(end) = received.find("\n\n") {
                let block: String = received.drain(..end + 2).collect();
                if let Some(data) = block.lines().find_map(|line| line.strip_prefix("data: ")) {
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let chunk = tokio::time::timeout(Duration::from_secs(10), stream.next()).await.unwrap().unwrap().unwrap();
            received.push_str(&String::from_utf8_lossy(&chunk));
        }
    };
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I look closer"})).await;
    alice.post(&format!("/api/games/{slug}/go"), json!({})).await;
    let mut drafts = Vec::new();
    let played = loop {
        let event = next_data(&mut received).await;
        match event["kind"].as_str() {
            Some("narrating") => drafts.push(event["payload"].clone()),
            Some("round_played") => break event,
            _ => {}
        }
    };
    assert!(!drafts.is_empty(), "no drafts before the round");
    assert!(drafts.iter().all(|draft| draft["round"] == 1 && draft.get("seq").is_none()));
    let narration = played["payload"]["round"]["narration"].as_str().unwrap();
    assert!(drafts.iter().all(|draft| narration.starts_with(draft["text"].as_str().unwrap())), "{drafts:?}");
    assert!(drafts.iter().any(|draft| !draft["text"].as_str().unwrap().is_empty()), "some narration before the end: {drafts:?}");
    assert!(server.state.hub.draft(1).is_none(), "the draft is gone once the round is played");
}

#[tokio::test]
async fn people_ask_to_join_and_any_member_decides() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let carol = sign_in(&server, "carol@example.com", Some("Carol"), false).await;
    let dave = sign_in(&server, "dave@example.com", Some("Dave"), false).await;
    let (_, game) = alice.post("/api/games", json!({"premise": "a sunken temple"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    let (_, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;

    // Carol has the link but no invite, so she asks.
    let (_, lobby) = carol.get(&format!("/api/games/{slug}")).await;
    assert_eq!((lobby["request"].clone(), lobby["invited_by"].clone()), (Value::Null, Value::Null));
    assert_eq!(carol.post(&format!("/api/games/{slug}/join"), json!({})).await.0, StatusCode::FORBIDDEN);
    let (status, asked) = carol.post(&format!("/api/games/{slug}/requests"), json!({})).await;
    assert_eq!((status, asked["request"]["status"].as_str()), (StatusCode::CREATED, Some("pending")));
    let (_, lobby) = carol.get(&format!("/api/games/{slug}")).await;
    assert_eq!(lobby["request"]["status"], "pending");

    // Members see the request, as an event and in the game.
    let (event, _) = bob.wait_for(&slug, "join_requested", 0).await;
    assert_eq!(event["payload"]["request"]["name"], "Carol");
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    let id = game["requests"][0]["id"].as_i64().unwrap();
    assert_eq!(carol.post(&format!("/api/games/{slug}/requests/{id}"), json!({"approve": true})).await.0, StatusCode::NOT_FOUND, "not hers to decide");

    // Alice and Bob both say yes at once: one of them lets her in, the other is told.
    let decide = format!("/api/games/{slug}/requests/{id}");
    let (first, second) = tokio::join!(alice.post(&decide, json!({"approve": true})), bob.post(&decide, json!({"approve": true})));
    let mut statuses = [first.0, second.0];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let refused = if first.0 == StatusCode::CONFLICT { &first.1 } else { &second.1 };
    assert!(refused["error"].as_str().unwrap().starts_with("Carol was already let in by "), "{refused}");
    let (_, game) = carol.get(&format!("/api/games/{slug}")).await;
    assert_eq!((game["member"].as_bool(), game["me"]["role"].as_str()), (Some(true), Some("player")));
    assert_eq!(game["members"].as_array().unwrap().len(), 3);
    assert!(game["requests"].as_array().unwrap().is_empty());

    // Dave asks and is turned away, and can't ask again straight off.
    dave.post(&format!("/api/games/{slug}/requests"), json!({})).await;
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    let id = game["requests"][0]["id"].as_i64().unwrap();
    assert_eq!(carol.post(&format!("/api/games/{slug}/requests/{id}"), json!({"approve": false})).await.0, StatusCode::OK, "new members decide too");
    let (_, lobby) = dave.get(&format!("/api/games/{slug}")).await;
    assert_eq!((lobby["request"]["status"].as_str(), lobby["request"]["decided_by"].as_str()), (Some("denied"), Some("Carol")));
    assert_eq!(dave.post(&format!("/api/games/{slug}/requests"), json!({})).await.0, StatusCode::FORBIDDEN);
    let (decided, _) = alice.wait_for(&slug, "request_decided", 0).await;
    assert_eq!((decided["payload"]["name"].as_str(), decided["payload"]["approved"].as_bool()), (Some("Carol"), Some(true)));
}

#[tokio::test]
async fn an_email_invite_lets_that_address_in() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, game) = alice.post("/api/games", json!({"premise": "a haunted mill"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();

    assert_eq!(alice.post(&format!("/api/games/{slug}/email-invites"), json!({"email": "nope"})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(alice.post(&format!("/api/games/{slug}/email-invites"), json!({"email": "alice@example.com"})).await.0, StatusCode::CONFLICT);
    assert_eq!(bob.post(&format!("/api/games/{slug}/email-invites"), json!({"email": "erin@example.com"})).await.0, StatusCode::NOT_FOUND, "members only");
    assert_eq!(alice.post(&format!("/api/games/{slug}/email-invites"), json!({"email": " Erin@Example.com "})).await.0, StatusCode::NO_CONTENT);
    let sent = server.outbox.sent.lock().unwrap().iter().find(|email| email.to == "erin@example.com").map(|email| (email.subject.clone(), email.body.clone())).unwrap();
    assert_eq!(sent.0, "Alice invited you to an adventure");
    assert!(sent.1.contains(&format!("/g/{slug}")) && sent.1.contains("a haunted mill"), "{}", sent.1);

    // Bob wasn't invited; Erin was, and joins once she signs in with that address.
    assert_eq!(bob.post(&format!("/api/games/{slug}/join"), json!({})).await.0, StatusCode::FORBIDDEN);
    let erin = sign_in(&server, "erin@example.com", Some("Erin"), true).await;
    let (_, lobby) = erin.get(&format!("/api/games/{slug}")).await;
    assert_eq!(lobby["invited_by"], "Alice");
    let (status, game) = erin.post(&format!("/api/games/{slug}/join"), json!({})).await;
    assert_eq!((status, game["me"]["entity_id"].as_str()), (StatusCode::OK, Some("erin")), "{game}");
    let (_, lobby) = sign_in(&server, "erin2@example.com", Some("Erin"), false).await.get(&format!("/api/games/{slug}")).await;
    assert_eq!(lobby["invited_by"], Value::Null, "the invite was for one address");
}

#[tokio::test]
async fn the_party_chats_and_the_dm_never_hears_it() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let outsider = sign_in(&server, "eve@example.com", Some("Eve"), false).await;
    let (_, game) = alice.post("/api/games", json!({"premise": "a frozen pass"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    let (_, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;

    let (status, sent) = alice.post(&format!("/api/games/{slug}/chat"), json!({"text": "  secret plan: betray the innkeeper  "})).await;
    assert_eq!((status, sent["message"]["text"].as_str(), sent["message"]["name"].as_str()), (StatusCode::CREATED, Some("secret plan: betray the innkeeper"), Some("Alice")));
    assert_eq!(alice.post(&format!("/api/games/{slug}/chat"), json!({"text": "   "})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(outsider.post(&format!("/api/games/{slug}/chat"), json!({"text": "hi"})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(outsider.get(&format!("/api/games/{slug}/chat")).await.0, StatusCode::NOT_FOUND);

    // Bob gets it as an event, and it's in the game and its history.
    let (event, _) = bob.wait_for(&slug, "chat", 0).await;
    assert_eq!(event["payload"]["message"]["text"], "secret plan: betray the innkeeper");
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["chat"][0]["name"], "Alice");
    let (_, history) = bob.get(&format!("/api/games/{slug}/chat?before={}", sent["message"]["id"].as_i64().unwrap() + 1)).await;
    assert_eq!(history["messages"].as_array().unwrap().len(), 1);

    // Too many at once is refused.
    let mut refused = false;
    for n in 0..12 {
        if bob.post(&format!("/api/games/{slug}/chat"), json!({"text": format!("spam {n}")})).await.0 == StatusCode::TOO_MANY_REQUESTS {
            refused = true;
        }
    }
    assert!(refused);

    // Rounds are played without any of it.
    alice.post(&format!("/api/games/{slug}/start"), json!({})).await;
    let (_, seq) = alice.wait_for(&slug, "round_played", 0).await;
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I wave"})).await;
    alice.post(&format!("/api/games/{slug}/go"), json!({})).await;
    alice.wait_for(&slug, "round_played", seq).await;
    let requests = server.claude.lock().unwrap().clone();
    assert_eq!(requests.len(), 2);
    for request in &requests {
        let sent = request.to_string();
        assert!(!sent.contains("betray the innkeeper") && !sent.contains("spam"), "chat reached the DM: {sent}");
    }
}

#[tokio::test]
async fn spectators_watch_through_a_link_without_the_partys_chat() {
    let server = serve().await;
    let (alice, slug, seq) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;
    let anyone = reqwest::Client::new();
    let watch = async |path: &str| {
        let response = anyone.get(format!("{}/api/watch/{path}", server.base)).send().await.unwrap();
        let status = response.status();
        (status, response.json::<Value>().await.unwrap_or(Value::Null))
    };

    // Only the owner turns it on, and the whole party sees the link.
    assert_eq!(bob.post(&format!("/api/games/{slug}/watch"), json!({"on": true})).await.0, StatusCode::FORBIDDEN);
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert!(game["watch_url"].is_null());
    let (status, link) = alice.post(&format!("/api/games/{slug}/watch"), json!({"on": true})).await;
    assert_eq!(status, StatusCode::OK);
    let url = link["watch_url"].as_str().unwrap().to_string();
    let token = url.rsplit('/').next().unwrap().to_string();
    assert_eq!(url, format!("{}/watch/{token}", server.base));
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["watch_url"], url.as_str());

    // Someone not signed in sees the story, map and party, and nothing private.
    alice.post(&format!("/api/games/{slug}/chat"), json!({"text": "secret plan: betray the innkeeper"})).await;
    let (status, view) = watch(&token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!((view["spectator"].as_bool(), view["rounds"].as_array().unwrap().len(), view["members"].as_array().unwrap().len()), (Some(true), 1, 2));
    let shown = view.to_string();
    for private in ["betray", "@example.com", &slug, "\"chat\"", "\"requests\"", "\"me\"", "watch_url"] {
        assert!(!shown.contains(private), "a spectator saw {private}: {shown}");
    }
    assert_eq!(watch("not-a-link").await.0, StatusCode::NOT_FOUND);

    // As it's played, they get the actions and rounds, but not the chat.
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I wave"})).await;
    alice.post(&format!("/api/games/{slug}/go"), json!({})).await;
    alice.wait_for(&slug, "round_played", seq).await;
    let (_, polled) = watch(&format!("{token}/poll?after={seq}")).await;
    let kinds: Vec<&str> = polled["events"].as_array().unwrap().iter().map(|event| event["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["member_joined", "action", "round_started", "round_played"], "{polled}");
    assert!(!polled.to_string().contains("betray"));
    let (_, after_all) = watch(&format!("{token}/poll?after={}", polled["last_seq"])).await;
    assert!(after_all["events"].as_array().unwrap().is_empty());

    // Watching as a stream counts them, for the party to see.
    let response = anyone.get(format!("{}/api/watch/{token}/events?after={}", server.base, polled["last_seq"])).send().await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.bytes_stream();
    let mut received = String::new();
    let mut next_data = async |received: &mut String| -> Value {
        loop {
            if let Some(end) = received.find("\n\n") {
                let block: String = received.drain(..end + 2).collect();
                if let Some(data) = block.lines().find_map(|line| line.strip_prefix("data: ")) {
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let chunk = tokio::time::timeout(Duration::from_secs(10), stream.next()).await.unwrap().unwrap().unwrap();
            received.push_str(&String::from_utf8_lossy(&chunk));
        }
    };
    assert_eq!(next_data(&mut received).await["payload"]["watching"], 1);
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["watching"], 1);
    assert!(!game["members"].as_array().unwrap().iter().any(|member| member["online"] == true && member["name"] == "Bob"), "spectators aren't players");

    // A new link stops the old one, and their stream ends.
    let (_, fresh) = alice.post(&format!("/api/games/{slug}/watch"), json!({"on": true})).await;
    assert_ne!(fresh["watch_url"], url.as_str());
    loop {
        let event = next_data(&mut received).await;
        assert_ne!(event["kind"], "watch_changed", "spectators aren't told about the link");
        if event["kind"] == "watch_closed" {
            break;
        }
    }
    assert_eq!(watch(&token).await.0, StatusCode::NOT_FOUND);
    let fresh_token = fresh["watch_url"].as_str().unwrap().rsplit('/').next().unwrap().to_string();
    assert_eq!(watch(&fresh_token).await.0, StatusCode::OK);
    let (_, off) = alice.post(&format!("/api/games/{slug}/watch"), json!({"on": false})).await;
    assert!(off["watch_url"].is_null());
    assert_eq!(watch(&fresh_token).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_game_starts_from_the_library_with_its_tileset() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let (status, library) = alice.get("/api/prompts").await;
    assert_eq!(status, StatusCode::OK);
    let prompt = |id: &str| library["prompts"].as_array().unwrap().iter().find(|prompt| prompt["id"] == id).unwrap().clone();
    let (lighthouse, sleeper) = (prompt("lighthouse"), prompt("sleeper-ship"));
    assert_eq!((lighthouse["tileset"].as_str(), sleeper["tileset"].as_str()), (Some("kaykit-kenney"), Some("kenney-scifi")));

    // The prompt decides how its map is drawn; a tileset asked for is ignored.
    let (status, game) = alice.post("/api/games", json!({"premise": sleeper["premise"], "prompt_id": "sleeper-ship", "tileset": "kenney-1bit"})).await;
    assert_eq!((status, game["tileset"].as_str()), (StatusCode::CREATED, Some("kenney-scifi")), "{game}");
    // Without one, the premise's words do.
    let (_, plain) = alice.post("/api/games", json!({"premise": "a quiet road"})).await;
    assert_eq!(plain["tileset"], "kaykit-kenney", "fantasy, when nothing says otherwise");
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, city) = bob.post("/api/games", json!({"premise": "a detective in a rainy city"})).await;
    assert_eq!(city["tileset"], "present-day", "{city}");

    assert_eq!(alice.post("/api/games", json!({"premise": "x", "prompt_id": "nope"})).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_library_games_secrets_reach_the_dm_but_never_the_players() {
    let server = serve().await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let (_, library) = alice.get("/api/prompts").await;
    let listed = library.to_string();
    assert!(!listed.contains("For the DM") && !listed.contains("Victory") && !listed.contains("Gull Wife"), "the library leaks secrets: {listed}");
    let lighthouse = library["prompts"].as_array().unwrap().iter().find(|prompt| prompt["id"] == "lighthouse").unwrap().clone();
    assert_eq!((lighthouse["length"].as_str(), lighthouse["content"].as_str()), (Some("short"), Some("teen")));
    assert!(lighthouse["premise"].as_str().unwrap().ends_with("Something up in the lamp room is moving."), "the premise stops before the DM's section: {lighthouse}");

    let (_, game) = alice.post("/api/games", json!({"premise": lighthouse["premise"], "prompt_id": "lighthouse"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    assert_eq!(game["best_party"], "2-4");
    alice.post(&format!("/api/games/{slug}/start"), json!({})).await;
    alice.wait_for(&slug, "round_played", 0).await;
    let sent = server.claude.lock().unwrap().last().unwrap().to_string();
    for part in ["Tone: eerie", "For you alone", "Gull Wife", "Length: short", "weather to storm", "Ada Vell"] {
        assert!(sent.contains(part), "{part:?} isn't in the round prompt");
    }
    let (_, view) = alice.get(&format!("/api/games/{slug}")).await;
    assert!(!view.to_string().contains("Gull Wife"), "the game view leaks the guide");
}

#[tokio::test]
async fn admins_see_games_and_players_whole_and_can_end_remove_and_disable() {
    let admins = std::env::temp_dir().join(format!("dm-admins-moderate-{}", std::process::id()));
    std::fs::write(&admins, "carol@example.com\n").unwrap();
    let file = admins.clone();
    let server = serve_with(move |config| config.admins_file = Some(file)).await;
    let (alice, slug, seq) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;
    let carol = sign_in(&server, "carol@example.com", Some("Carol"), false).await;

    // Only admins, and they see everything.
    assert_eq!(alice.get(&format!("/api/admin/games/{slug}")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.post(&format!("/api/admin/games/{slug}/end"), json!({})).await.0, StatusCode::NOT_FOUND);
    let (status, detail) = carol.get(&format!("/api/admin/games/{slug}")).await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    let party = detail["party"].as_array().unwrap();
    assert_eq!(party.len(), 2);
    assert!(party.iter().any(|member| member["email"] == "bob@example.com" && member["role"] == "player"), "{detail}");
    assert_eq!(detail["rounds"].as_array().unwrap().len(), 1);
    assert!(detail["world"]["entities"].is_array());

    // Every prompt and response is in the game log, round by round, for admins only.
    assert_eq!(alice.get(&format!("/api/admin/games/{slug}/log")).await.0, StatusCode::NOT_FOUND);
    let (_, log) = carol.get(&format!("/api/admin/games/{slug}/log")).await;
    assert!(log["rounds"][0]["api_calls"].as_i64().unwrap() >= 1, "{log}");
    let (_, opening) = carol.get(&format!("/api/admin/games/{slug}/log?round=0")).await;
    let entries = opening["entries"].as_array().unwrap();
    let prompt = entries.iter().find(|entry| entry["kind"] == "prompt").expect("the round's prompt");
    assert!(prompt["data"]["user"].as_str().unwrap().contains("This is the opening") && prompt["data"]["system"].is_string());
    let api = entries.iter().find(|entry| entry["kind"] == "api").expect("the request and response");
    assert!(api["data"]["request"]["messages"].is_array() && api["data"]["response"]["content"].is_array(), "{api}");
    let file = reqwest::Client::new().get(format!("{}/api/admin/games/{slug}/log.ndjson", server.base)).header("cookie", &carol.cookie).send().await.unwrap();
    assert_eq!(file.headers()["content-type"], "application/x-ndjson");
    assert!(file.text().await.unwrap().lines().count() >= entries.len());

    // Admins watch any game, without its link, and aren't counted as watching.
    let (status, view) = carol.get(&format!("/api/admin/games/{slug}/view")).await;
    assert_eq!((status, view["spectator"].as_bool()), (StatusCode::OK, Some(true)), "{view}");
    assert!(view.get("chat").is_none());
    assert_eq!(view["watching"], 0);

    // Taking Bob out of the game: his place, his character and his access go.
    let bob_id = party.iter().find(|member| member["email"] == "bob@example.com").unwrap()["user_id"].as_i64().unwrap();
    let alice_id = party.iter().find(|member| member["role"] == "owner").unwrap()["user_id"].as_i64().unwrap();
    assert_eq!(carol.post(&format!("/api/admin/games/{slug}/members/{alice_id}/remove"), json!({})).await.0, StatusCode::BAD_REQUEST, "not the owner");
    assert_eq!(carol.post(&format!("/api/admin/games/{slug}/members/{bob_id}/remove"), json!({})).await.0, StatusCode::NO_CONTENT);
    alice.wait_for(&slug, "member_left", seq).await;
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["members"].as_array().unwrap().len(), 1);
    assert!(!game["state"]["entities"].as_array().unwrap().iter().any(|entity| entity["id"] == "bob"), "his character is gone: {game}");
    let (_, theirs) = bob.get(&format!("/api/games/{slug}")).await;
    assert!(theirs.get("chat").is_none(), "he no longer sees the party: {theirs}");
    // And he's banned: no way back in, however he tries, until an admin lets him.
    assert_eq!(theirs["banned"], true, "{theirs}");
    let (_, fresh) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    assert_eq!(bob.post(&format!("/api/games/{slug}/join"), json!({"invite": fresh["token"]})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(bob.post(&format!("/api/games/{slug}/requests"), json!({})).await.0, StatusCode::FORBIDDEN);
    let (_, detail) = carol.get(&format!("/api/admin/games/{slug}")).await;
    assert_eq!(detail["banned"][0]["email"], "bob@example.com", "{detail}");
    let (_, his) = carol.get(&format!("/api/admin/users/{bob_id}")).await;
    assert_eq!((his["banned"][0]["slug"].as_str(), his["banned"][0]["banned_by"].as_str()), (Some(slug.as_str()), Some("Carol")), "{his}");
    assert_eq!(carol.post(&format!("/api/admin/games/{slug}/bans/{bob_id}/remove"), json!({})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(bob.get(&format!("/api/games/{slug}")).await.1["banned"], false);
    assert_eq!(bob.post(&format!("/api/games/{slug}/requests"), json!({})).await.0, StatusCode::CREATED, "he can ask again");

    // Ending it, for everyone.
    assert_eq!(carol.post(&format!("/api/admin/games/{slug}/end"), json!({})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(alice.get(&format!("/api/games/{slug}")).await.1["status"], "over");

    // Turning Bob's account off signs him out, and he can't sign back in.
    let (_, detail) = carol.get(&format!("/api/admin/users/{bob_id}")).await;
    assert_eq!((detail["user"]["email"].as_str(), detail["sessions"].as_array().map(Vec::len)), (Some("bob@example.com"), Some(1)), "{detail}");
    let carol_id = carol.get("/api/me").await.1["id"].as_i64().unwrap();
    assert_eq!(carol.post(&format!("/api/admin/users/{carol_id}/disabled"), json!({"disabled": true})).await.0, StatusCode::BAD_REQUEST, "not herself");
    assert_eq!(carol.post(&format!("/api/admin/users/{bob_id}/disabled"), json!({"disabled": true})).await.0, StatusCode::OK);
    assert_eq!(bob.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    let http = reqwest::Client::new();
    http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": "bob@example.com"})).send().await.unwrap();
    let body = server.outbox.sent.lock().unwrap().iter().rev().find(|sent| sent.to == "bob@example.com").unwrap().body.clone();
    let code = &body.split("code: ").nth(1).unwrap()[..6];
    let refused = http.post(format!("{}/api/auth/verify", server.base)).json(&json!({"email": "bob@example.com", "code": code})).send().await.unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    let (_, users) = carol.get("/api/admin/users").await;
    assert!(users["users"].as_array().unwrap().iter().any(|user| user["email"] == "bob@example.com" && user["disabled_at"].is_i64()));
    // And back on.
    assert_eq!(carol.post(&format!("/api/admin/users/{bob_id}/disabled"), json!({"disabled": false})).await.0, StatusCode::OK);
    sign_in(&server, "bob@example.com", None, false).await;
    std::fs::remove_file(&admins).ok();
}

/// Makes a game with Alice and starts it, returning her and its slug once the opening
/// has played.
async fn started_game(server: &Server) -> (Player, String, i64) {
    let alice = sign_in(server, "alice@example.com", Some("Alice"), false).await;
    let (_, game) = alice.post("/api/games", json!({"premise": "a quiet road"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    alice.post(&format!("/api/games/{slug}/start"), json!({})).await;
    let (_, seq) = alice.wait_for(&slug, "round_played", 0).await;
    (alice, slug, seq)
}

#[tokio::test]
async fn a_game_pauses_when_it_has_used_its_budget() {
    // Each fake round is 100 tokens in and 100 out on Opus 5.5: $0.0024.
    let server = serve_with(|config| config.game_cost_limit_usd = Some(0.002)).await;
    let (alice, slug, seq) = started_game(&server).await;
    let after_opening = server.claude.lock().unwrap().len();
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I walk on"})).await;
    let (paused, _) = alice.wait_for(&slug, "paused", seq).await;
    assert!(paused["payload"]["reason"].as_str().unwrap().contains("$0.00 budget"), "{paused}");
    assert_eq!(server.claude.lock().unwrap().len(), after_opening, "no second round was played");
    // The action waits for the budget to be raised.
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["pending"].as_array().unwrap().len(), 1);
    assert!(game["pending"][0]["sent_at"].as_i64().unwrap() > 0, "pending actions say when they were sent: {game}");
    let (status, log) = alice.get(&format!("/api/games/{slug}/log")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(log.as_str().unwrap().contains("\"kind\":\"cost\""), "each round's cost is logged");
}

#[tokio::test]
async fn an_owners_games_pause_at_their_daily_budget() {
    let server = serve_with(|config| config.user_daily_cost_usd = Some(0.002)).await;
    let (alice, slug, seq) = started_game(&server).await;
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I walk on"})).await;
    let (paused, _) = alice.wait_for(&slug, "paused", seq).await;
    assert!(paused["payload"]["reason"].as_str().unwrap().contains("for the last day"), "{paused}");
}

#[tokio::test]
async fn a_paused_opening_says_why_and_plays_once_the_budget_frees_up() {
    let server = serve_with(|config| config.user_daily_cost_usd = Some(0.002)).await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let (_, game) = alice.post("/api/games", json!({"premise": "a quiet road"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    // Alice's other games have spent today's budget.
    let spend = |created_at: i64| {
        let slug = slug.clone();
        server
            .state
            .db
            .with(move |connection| {
                connection.execute(
                    "INSERT INTO spend (game_id, owner_id, round, cost_usd, created_at) SELECT id, owner_id, 0, 1.0, ?2 FROM games WHERE slug = ?1",
                    rusqlite::params![slug, created_at],
                )
            })
            .unwrap();
    };
    spend(4_102_444_800_000);
    alice.post(&format!("/api/games/{slug}/start"), json!({})).await;
    let (_, seq) = alice.wait_for(&slug, "paused", 0).await;

    // A page opened after the pause still says why.
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["round"], 0);
    assert!(game["paused"].as_str().unwrap().contains("for the last day"), "{game}");
    assert!(server.claude.lock().unwrap().is_empty());

    // Once that spend is a day old, the opening plays without anyone acting.
    server.state.db.with(|connection| connection.execute("UPDATE spend SET created_at = 0", [])).unwrap();
    alice.wait_for(&slug, "round_played", seq).await;
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["round"], 1);
    assert!(game["paused"].is_null(), "{game}");
}

#[tokio::test]
async fn sign_in_is_limited_by_ip_and_trusts_forwarding_only_when_told() {
    async fn login(server: &Server, email: &str, forwarded_for: Option<&str>) -> StatusCode {
        let mut request = reqwest::Client::new().post(format!("{}/api/auth/login", server.base)).json(&json!({"email": email}));
        if let Some(address) = forwarded_for {
            request = request.header("x-forwarded-for", address);
        }
        request.send().await.unwrap().status()
    }

    // Without trusting a proxy, every request is from 127.0.0.1, whatever it claims.
    let server = serve().await;
    for n in 0..20 {
        assert_eq!(login(&server, &format!("p{n}@example.com"), Some(&format!("198.51.100.{n}"))).await, StatusCode::NO_CONTENT);
    }
    assert_eq!(login(&server, "one-more@example.com", Some("198.51.100.99")).await, StatusCode::TOO_MANY_REQUESTS);

    // Behind a trusted local proxy, the last forwarded address is the client.
    let server = serve_with(|config| config.trust_proxy = true).await;
    for n in 0..20 {
        login(&server, &format!("p{n}@example.com"), Some("6.6.6.6, 198.51.100.1")).await;
    }
    assert_eq!(login(&server, "one-more@example.com", Some("198.51.100.1")).await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(login(&server, "someone@example.com", Some("198.51.100.2")).await, StatusCode::NO_CONTENT, "another client has its own limit");
}

#[tokio::test]
async fn every_answer_carries_security_headers() {
    let server = serve().await;
    for path in ["/", "/api/prompts", "/health"] {
        let response = reqwest::get(format!("{}{path}", server.base)).await.unwrap();
        let headers = response.headers();
        assert!(headers["content-security-policy"].to_str().unwrap().contains("frame-ancestors 'none'"), "{path}");
        assert_eq!(headers["x-content-type-options"], "nosniff", "{path}");
        assert!(headers.get("strict-transport-security").is_none(), "no HSTS over plain HTTP");
    }
}

#[tokio::test]
async fn shutting_down_ends_event_streams() {
    let server = serve().await;
    let (alice, slug, _) = started_game(&server).await;
    let after_opening = server.claude.lock().unwrap().len();
    let response = alice.http.get(format!("{}/api/games/{slug}/events", server.base)).header("cookie", &alice.cookie).send().await.unwrap();
    let mut stream = response.bytes_stream();
    // The first message is who's here; then the stream waits for news.
    tokio::time::timeout(Duration::from_secs(5), stream.next()).await.unwrap().unwrap().unwrap();
    server.state.tables.close();
    server.state.hub.shut_down();
    let ended = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(chunk) = stream.next().await {
            chunk.unwrap();
        }
    })
    .await;
    assert!(ended.is_ok(), "the stream should end when the server shuts down");
    assert!(server.state.tables.wait_idle(Duration::from_secs(5)).await);
    // And no new rounds start.
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "hello?"})).await;
    alice.post(&format!("/api/games/{slug}/go"), json!({})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.claude.lock().unwrap().len(), after_opening);
}

// Signing in with Google, against a fake token endpoint. The fake treats each code as
// the ID token's claims (base64url JSON), so a test decides what "Google" says.

const GOOGLE_CLIENT: &str = "client-1.apps.googleusercontent.com";

async fn fake_google() -> (dm_server::config::GoogleConfig, Seen) {
    use base64::Engine;
    async fn token(State(seen): State<Seen>, axum::Form(form): axum::Form<std::collections::HashMap<String, String>>) -> axum::response::Response {
        use axum::response::IntoResponse;
        let code = form.get("code").cloned().unwrap_or_default();
        seen.lock().unwrap().push(json!(form));
        if code == "refused" {
            return (StatusCode::BAD_REQUEST, Json(json!({"error": "invalid_grant"}))).into_response();
        }
        let header = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        Json(json!({"access_token": "unused", "id_token": format!("{header}.{code}.signature")})).into_response()
    }
    let seen: Seen = Arc::default();
    let app = Router::new().route("/token", post(token)).with_state(Arc::clone(&seen));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut google = dm_server::config::GoogleConfig::new(GOOGLE_CLIENT.to_string(), "google-secret".to_string());
    google.auth_url = "https://accounts.example/auth".to_string();
    google.token_url = format!("http://127.0.0.1:{port}/token");
    (google, seen)
}

async fn serve_with_google() -> (Server, Seen) {
    let (google, seen) = fake_google().await;
    (serve_with(move |config| config.google = Some(google)).await, seen)
}

/// What came back from the callback: where it sends the browser, and the cookies it set.
struct Landed {
    location: String,
    cookies: Vec<String>,
    /// The PKCE challenge sent to Google at the start.
    challenge: String,
}

impl Landed {
    fn session(&self) -> Option<&str> {
        self.cookies.iter().find(|cookie| cookie.starts_with("dm_session=")).map(|cookie| cookie.split(';').next().unwrap())
    }
}

/// Starts a Google sign-in as a browser would, then comes back from "Google" with an
/// ID token whose claims `adjust` may change, and the callback query `query` makes.
async fn sign_in_with_google(server: &Server, next: &str, adjust: impl FnOnce(&mut Value), query: impl FnOnce(&str, &str) -> String) -> Landed {
    use base64::Engine;
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let start = reqwest::Url::parse_with_params(&format!("{}/api/auth/google", server.base), [("next", next)]).unwrap();
    let started = http.get(start).send().await.unwrap();
    assert_eq!(started.status(), StatusCode::SEE_OTHER);
    let to_google = reqwest::Url::parse(started.headers()["location"].to_str().unwrap()).unwrap();
    assert!(to_google.as_str().starts_with("https://accounts.example/auth?"));
    let asked: std::collections::HashMap<String, String> = to_google.query_pairs().into_owned().collect();
    assert_eq!(asked["client_id"], GOOGLE_CLIENT);
    assert_eq!(asked["redirect_uri"], format!("{}/api/auth/google/callback", server.base));
    assert_eq!((asked["scope"].as_str(), asked["code_challenge_method"].as_str()), ("openid email profile", "S256"));
    let flow_cookie = started.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
    assert!(flow_cookie.starts_with("dm_google="), "{flow_cookie}");

    let mut claims = json!({
        "iss": "https://accounts.google.com", "aud": GOOGLE_CLIENT, "exp": 4_000_000_000i64, "nonce": asked["nonce"],
        "email": "carol@example.com", "email_verified": true, "given_name": "Carol", "name": "Carol Danvers",
    });
    adjust(&mut claims);
    let code = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(claims.to_string());
    let back = http
        .get(format!("{}/api/auth/google/callback?{}", server.base, query(&code, &asked["state"])))
        .header("cookie", flow_cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(back.status(), StatusCode::SEE_OTHER);
    let cookies = back.headers().get_all("set-cookie").iter().map(|value| value.to_str().unwrap().to_string()).collect::<Vec<_>>();
    assert!(cookies.iter().any(|cookie| cookie.starts_with("dm_google=;") && cookie.contains("Max-Age=0")), "the flow's cookie is used once: {cookies:?}");
    Landed { location: back.headers()["location"].to_str().unwrap().to_string(), cookies, challenge: asked["code_challenge"].clone() }
}

fn usual(code: &str, state: &str) -> String {
    format!("code={code}&state={state}")
}

#[tokio::test]
async fn signs_in_with_google_to_the_account_with_that_address() {
    use base64::Engine;
    use sha2::Digest;
    let (server, google) = serve_with_google().await;
    let (_, methods) = sign_in(&server, "alice@example.com", Some("Alice"), false).await.get("/api/auth/methods").await;
    assert_eq!(methods, json!({"email": true, "google": true}));

    // Someone who signed in by email before: the same account, and their name stays.
    let landed = sign_in_with_google(&server, "/g/some-game?invite=abc", |claims| claims["email"] = json!("Alice@Example.com"), usual).await;
    assert_eq!(landed.location, "/g/some-game?invite=abc", "back to where sign-in started");
    let alice = Player { http: reqwest::Client::new(), base: server.base.clone(), cookie: landed.session().unwrap().to_string() };
    let (status, me) = alice.get("/api/me").await;
    assert_eq!((status, me["email"].as_str(), me["display_name"].as_str()), (StatusCode::OK, Some("alice@example.com"), Some("Alice")));
    assert!(landed.cookies.iter().any(|cookie| cookie.starts_with("dm_session=") && cookie.contains("HttpOnly")));

    // The code was exchanged with the client secret and the PKCE verifier.
    let exchanged = google.lock().unwrap().last().unwrap().clone();
    assert_eq!((exchanged["client_secret"].as_str(), exchanged["grant_type"].as_str()), (Some("google-secret"), Some("authorization_code")));
    let verifier = exchanged["code_verifier"].as_str().unwrap();
    assert_eq!(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier)), landed.challenge);

    // Someone new: an account, named from Google. Nowhere safe to go back to: home.
    let landed = sign_in_with_google(&server, "//evil.example", |_| {}, usual).await;
    assert_eq!(landed.location, "/");
    let carol = Player { http: reqwest::Client::new(), base: server.base.clone(), cookie: landed.session().unwrap().to_string() };
    let (_, me) = carol.get("/api/me").await;
    assert_eq!((me["email"].as_str(), me["display_name"].as_str()), (Some("carol@example.com"), Some("Carol")));
}

#[tokio::test]
async fn refuses_google_sign_ins_that_dont_check_out() {
    let (server, _) = serve_with_google().await;
    let refused = |landed: Landed, why: &str| {
        assert!(landed.location.starts_with("/login?error="), "{why}: {}", landed.location);
        assert_eq!(landed.session(), None, "{why}: no session");
        landed.location
    };
    refused(sign_in_with_google(&server, "/", |_| {}, |code, _| format!("code={code}&state=forged")).await, "another sign-in's state");
    refused(sign_in_with_google(&server, "/", |claims| claims["nonce"] = json!("replayed"), usual).await, "another sign-in's nonce");
    refused(sign_in_with_google(&server, "/", |claims| claims["aud"] = json!("someone-else"), usual).await, "a token for another app");
    refused(sign_in_with_google(&server, "/", |claims| claims["iss"] = json!("https://evil.example"), usual).await, "a token from elsewhere");
    refused(sign_in_with_google(&server, "/", |claims| claims["exp"] = json!(1), usual).await, "an expired token");
    refused(sign_in_with_google(&server, "/", |_| {}, |_, state| format!("code=refused&state={state}")).await, "Google refused the code");
    let unverified = refused(sign_in_with_google(&server, "/", |claims| claims["email_verified"] = json!(false), usual).await, "unverified");
    assert!(unverified.contains("verified"), "says why: {unverified}");
    let cancelled = refused(sign_in_with_google(&server, "/", |_| {}, |_, state| format!("error=access_denied&state={state}")).await, "cancelled");
    assert!(cancelled.contains("cancelled"), "{cancelled}");

    // Coming back without the cookie from the start, as a forged link would.
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let forged = http.get(format!("{}/api/auth/google/callback?code=abc&state=abc", server.base)).send().await.unwrap();
    assert_eq!(forged.status(), StatusCode::SEE_OTHER);
    assert!(forged.headers()["location"].to_str().unwrap().starts_with("/login?error="));
    assert!(!forged.headers().get_all("set-cookie").iter().any(|cookie| cookie.to_str().unwrap().starts_with("dm_session=")));
}

#[tokio::test]
async fn offers_google_only_when_its_set_up() {
    let server = serve().await;
    let (status, methods) = sign_in(&server, "dave@example.com", None, false).await.get("/api/auth/methods").await;
    assert_eq!((status, methods), (StatusCode::OK, json!({"email": true, "google": false})));
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    assert_eq!(http.get(format!("{}/api/auth/google", server.base)).send().await.unwrap().status(), StatusCode::NOT_FOUND);
}

// Notifications, against a fake push service that keeps what it's sent. A path
// ending in "gone" answers 410, as a push service does for an expired subscription.

type Pushed = Arc<Mutex<Vec<(String, axum::http::HeaderMap, Vec<u8>)>>>;

async fn fake_push_service() -> (String, Pushed) {
    async fn receive(
        State(seen): State<Pushed>,
        axum::extract::Path(device): axum::extract::Path<String>,
        headers: axum::http::HeaderMap,
        body: axum::body::Bytes,
    ) -> StatusCode {
        let gone = device.ends_with("gone");
        seen.lock().unwrap().push((device, headers, body.to_vec()));
        if gone { StatusCode::GONE } else { StatusCode::CREATED }
    }
    let seen: Pushed = Arc::default();
    let app = Router::new().route("/push/{device}", post(receive)).with_state(Arc::clone(&seen));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, seen)
}

/// A device's keys and the subscription its browser would send.
fn device(endpoint: String) -> (p256::SecretKey, Vec<u8>, Value) {
    use base64::Engine;
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let secret = p256::SecretKey::from_slice(&rand::random::<[u8; 32]>()).unwrap();
    let auth: [u8; 16] = rand::random();
    let subscription = json!({
        "endpoint": endpoint, "expirationTime": null,
        "keys": {"p256dh": b64.encode(secret.public_key().to_encoded_point(false).as_bytes()), "auth": b64.encode(auth)},
    });
    (secret, auth.to_vec(), subscription)
}

#[tokio::test]
async fn notifies_players_away_from_the_game_on_their_devices() {
    let (service, pushed) = fake_push_service().await;
    let (private, public) = dm_server::push::generate_key();
    let server = serve_with(|config| {
        config.vapid_private_key = Some(private);
        config.vapid_subject = Some("mailto:dm@example.com".to_string());
        config.push_any_endpoint = true;
    })
    .await;
    let (alice, slug, seq) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, invite) = alice.post(&format!("/api/games/{slug}/invites"), json!({})).await;
    bob.post(&format!("/api/games/{slug}/join"), json!({"invite": invite["token"]})).await;

    let (status, key) = bob.get("/api/push/key").await;
    assert_eq!((status, key["public_key"].as_str()), (StatusCode::OK, Some(public.as_str())));
    let (bob_device, bob_auth, bob_subscription) = device(format!("{service}/push/bob-phone"));
    let (_, _, bob_old_device) = device(format!("{service}/push/bob-old-gone"));
    let (_, _, alice_subscription) = device(format!("{service}/push/alice-laptop"));
    for (player, subscription) in [(&bob, &bob_subscription), (&bob, &bob_old_device), (&alice, &alice_subscription)] {
        assert_eq!(player.post("/api/push/subscriptions", subscription.clone()).await.0, StatusCode::NO_CONTENT);
        assert_eq!(player.post(&format!("/api/games/{slug}/notify"), json!({"on": true})).await.0, StatusCode::NO_CONTENT);
    }
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["me"]["notify"], true);
    let broken = json!({"endpoint": format!("{service}/push/x"), "keys": {"p256dh": "AAAA", "auth": "AAAA"}});
    assert_eq!(bob.post("/api/push/subscriptions", broken).await.0, StatusCode::BAD_REQUEST);

    // Alice has the game open (she's polling); Bob doesn't. A round is played.
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I walk on"})).await;
    alice.wait_for(&slug, "round_played", seq).await;
    for _ in 0..50 {
        if pushed.lock().unwrap().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let sent = pushed.lock().unwrap().clone();
    let mut devices: Vec<&str> = sent.iter().map(|(device, _, _)| device.as_str()).collect();
    devices.sort_unstable();
    assert_eq!(devices, ["bob-old-gone", "bob-phone"], "only Bob's devices: Alice is looking at the game");

    let (_, headers, body) = sent.iter().find(|(device, _, _)| device == "bob-phone").unwrap();
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert_eq!(headers["ttl"], "43200");
    assert!(headers["authorization"].to_str().unwrap().starts_with("vapid t="));
    assert!(headers["authorization"].to_str().unwrap().ends_with(&format!(", k={public}")));
    assert_eq!(headers["topic"].to_str().unwrap().len(), 32);
    let message: Value = serde_json::from_slice(&dm_server::push::decrypt(&bob_device, &bob_auth, body).unwrap()).unwrap();
    assert_eq!(message["title"], "a quiet road");
    assert_eq!(message["url"], format!("/g/{slug}"));
    assert!(message["body"].as_str().unwrap().starts_with("Round 2 is in. Your move.\nThe cave glows."), "{message}");

    // The expired device is forgotten; Bob's phone isn't.
    let left = dm_server::store::push_targets(&server.state.db, dm_server::store::by_slug(&server.state.db, &slug).unwrap().unwrap().id).unwrap();
    let mut endpoints: Vec<String> = left.into_iter().map(|(_, subscription)| subscription.endpoint).collect();
    endpoints.sort_unstable();
    assert_eq!(endpoints, [format!("{service}/push/alice-laptop"), format!("{service}/push/bob-phone")]);

    // Turned off, Bob hears nothing more.
    bob.post(&format!("/api/games/{slug}/notify"), json!({"on": false})).await;
    let (_, game) = bob.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["me"]["notify"], false);
    assert_eq!(bob.post("/api/push/unsubscribe", json!({"endpoint": format!("{service}/push/bob-phone")})).await.0, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn has_no_notifications_without_a_key() {
    let server = serve().await;
    let player = sign_in(&server, "dana@example.com", None, false).await;
    assert_eq!(player.get("/api/push/key").await.0, StatusCode::NOT_FOUND);
    let (_, _, subscription) = device("https://fcm.googleapis.com/fcm/send/abc".to_string());
    assert_eq!(player.post("/api/push/subscriptions", subscription).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn only_admins_see_the_admin_panel() {
    let admins = std::env::temp_dir().join(format!("dm-admins-{}", std::process::id()));
    std::fs::write(&admins, "# admins\nALICE@example.com\n").unwrap();
    let file = admins.clone();
    let server = serve_with(move |config| config.admins_file = Some(file)).await;
    let (alice, slug, _) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;

    assert_eq!(alice.get("/api/me").await.1["admin"], true);
    // Signing in says so too, so the app can show the way in at once.
    let http = reqwest::Client::new();
    http.post(format!("{}/api/auth/login", server.base)).json(&json!({"email": "alice@example.com"})).send().await.unwrap();
    let body = server.outbox.sent.lock().unwrap().iter().rev().find(|sent| sent.to == "alice@example.com").unwrap().body.clone();
    let code = &body.split("code: ").nth(1).unwrap()[..6];
    let signed_in: Value = http.post(format!("{}/api/auth/verify", server.base)).json(&json!({"email": "alice@example.com", "code": code})).send().await.unwrap().json().await.unwrap();
    assert_eq!(signed_in["admin"], true, "{signed_in}");
    assert_eq!(bob.get("/api/me").await.1["admin"], false);
    assert_eq!(bob.get("/api/admin").await.0, StatusCode::NOT_FOUND, "the panel is hidden from everyone else");

    let (status, panel) = alice.get("/api/admin").await;
    assert_eq!(status, StatusCode::OK, "{panel}");
    assert_eq!(panel["totals"]["users"], 2);
    assert_eq!(panel["totals"]["games"], 1);
    assert_eq!(panel["totals"]["rounds"], 1);
    let days = panel["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    let today = days.last().unwrap();
    assert_eq!((today["users"].as_i64(), today["games"].as_i64(), today["rounds"].as_i64()), (Some(2), Some(1), Some(1)), "{today}");
    let game = &panel["recent_games"][0];
    assert_eq!(game["slug"], slug.as_str());
    assert_eq!(game["owner"], "Alice");
    assert_eq!(panel["settings"]["model"], "claude-opus-5-5");

    // The players, newest first, with their games, and each one's games.
    assert_eq!(bob.get("/api/admin/users").await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.get("/api/admin/users/1").await.0, StatusCode::NOT_FOUND);
    let (status, users) = alice.get("/api/admin/users").await;
    assert_eq!(status, StatusCode::OK, "{users}");
    let users = users["users"].as_array().unwrap();
    assert_eq!(users.len(), 2);
    let alice_row = users.iter().find(|user| user["email"] == "alice@example.com").unwrap();
    assert_eq!((alice_row["name"].as_str(), alice_row["admin"].as_bool(), alice_row["games_owned"].as_i64(), alice_row["games_active"].as_i64()), (Some("Alice"), Some(true), Some(1), Some(1)), "{alice_row}");
    assert!(alice_row["last_seen"].as_i64().is_some(), "{alice_row}");
    let bob_row = users.iter().find(|user| user["email"] == "bob@example.com").unwrap();
    assert_eq!((bob_row["admin"].as_bool(), bob_row["games_owned"].as_i64()), (Some(false), Some(0)));
    let (_, games) = alice.get(&format!("/api/admin/users/{}", alice_row["id"])).await;
    assert_eq!((games["games"][0]["slug"].as_str(), games["games"][0]["role"].as_str()), (Some(slug.as_str()), Some("owner")), "{games}");

    // Taken off the list, she loses it at once.
    std::fs::write(&admins, "bob@example.com\n").unwrap();
    assert_eq!(alice.get("/api/admin").await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.get("/api/admin").await.0, StatusCode::OK);
    std::fs::remove_file(&admins).ok();
}

#[tokio::test]
async fn admins_api_tokens_work_only_for_the_admin_api_and_only_while_theirs() {
    let admins = std::env::temp_dir().join(format!("dm-admins-tokens-{}", std::process::id()));
    std::fs::write(&admins, "alice@example.com\n").unwrap();
    let file = admins.clone();
    let server = serve_with(move |config| config.admins_file = Some(file)).await;
    let (alice, slug, _) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let http = reqwest::Client::new();
    let with_token = |method: reqwest::Method, path: &str, token: &str| http.request(method, format!("{}{path}", server.base)).bearer_auth(token);

    // Only admins make them, in the browser, and see them once.
    assert_eq!(bob.post("/api/admin/tokens", json!({"name": "mine"})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(alice.post("/api/admin/tokens", json!({"name": "  "})).await.0, StatusCode::BAD_REQUEST);
    let (status, made) = alice.post("/api/admin/tokens", json!({"name": "Claude"})).await;
    assert_eq!(status, StatusCode::OK, "{made}");
    let token = made["token"].as_str().unwrap().to_string();
    assert!(token.starts_with("dmadm_"));
    let (_, listed) = alice.get("/api/admin/tokens").await;
    assert_eq!(listed["tokens"][0]["name"], "Claude");
    assert!(!listed.to_string().contains(&token));

    // It reads and runs the admin API, with no browser's Origin.
    let overview = with_token(reqwest::Method::GET, "/api/admin", &token).send().await.unwrap();
    assert_eq!(overview.status(), StatusCode::OK);
    let games: Value = with_token(reqwest::Method::GET, "/api/admin/games?status=active", &token).send().await.unwrap().json().await.unwrap();
    assert_eq!(games["games"][0]["slug"], slug.as_str());
    let (_, listed) = alice.get("/api/admin/tokens").await;
    assert!(listed["tokens"][0]["last_used_at"].is_i64(), "{listed}");
    let ended = with_token(reqwest::Method::POST, &format!("/api/admin/games/{slug}/end"), &token).json(&json!({})).send().await.unwrap();
    assert!(ended.status().is_success(), "{}", ended.status());

    // But nothing else: not the player's API, and not making more tokens.
    assert_eq!(with_token(reqwest::Method::GET, "/api/games", &token).send().await.unwrap().status(), StatusCode::UNAUTHORIZED);
    assert_eq!(with_token(reqwest::Method::GET, "/api/admin/tokens", &token).send().await.unwrap().status(), StatusCode::NOT_FOUND);
    let more = with_token(reqwest::Method::POST, "/api/admin/tokens", &token).json(&json!({"name": "more"})).send().await.unwrap();
    assert_eq!(more.status(), StatusCode::NOT_FOUND);
    assert_eq!(with_token(reqwest::Method::GET, "/api/admin", "dmadm_wrong").send().await.unwrap().status(), StatusCode::NOT_FOUND);

    // It stops when its owner is no longer an admin, and when revoked.
    std::fs::write(&admins, "").unwrap();
    assert_eq!(with_token(reqwest::Method::GET, "/api/admin", &token).send().await.unwrap().status(), StatusCode::NOT_FOUND);
    std::fs::write(&admins, "alice@example.com\n").unwrap();
    assert_eq!(with_token(reqwest::Method::GET, "/api/admin", &token).send().await.unwrap().status(), StatusCode::OK);
    let id = made["row"]["id"].as_i64().unwrap();
    assert_eq!(bob.post(&format!("/api/admin/tokens/{id}/revoke"), json!({})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(alice.post(&format!("/api/admin/tokens/{id}/revoke"), json!({})).await.0, StatusCode::NO_CONTENT);
    assert_eq!(with_token(reqwest::Method::GET, "/api/admin", &token).send().await.unwrap().status(), StatusCode::NOT_FOUND);
    assert_eq!(alice.get("/api/admin/tokens").await.1["tokens"], json!([]));
}

#[tokio::test]
async fn admins_change_settings_live_see_status_and_errors_sign_players_out_and_every_change_is_audited() {
    let admins = std::env::temp_dir().join(format!("dm-admins-settings-{}", std::process::id()));
    std::fs::write(&admins, "alice@example.com\n").unwrap();
    let file = admins.clone();
    let server = serve_with(move |config| config.admins_file = Some(file)).await;
    let (alice, slug, _) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    let (_, token) = alice.post("/api/admin/tokens", json!({"name": "Claude"})).await;
    let token = token["token"].as_str().unwrap().to_string();
    let http = reqwest::Client::new();

    // Only admins.
    assert_eq!(bob.get("/api/admin/settings").await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.post("/api/admin/settings", json!({"set": {"max_active_games": 1}})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.get("/api/admin/status").await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.get("/api/admin/errors").await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.get("/api/admin/audit").await.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.post("/api/admin/users/1/sign-out", json!({})).await.0, StatusCode::NOT_FOUND);

    // A change takes effect at once: Bob can't start a game once only one may run.
    let (status, settings) = alice.get("/api/admin/settings").await;
    assert_eq!((status, settings["current"]["max_active_games"].as_u64()), (StatusCode::OK, Some(10)));
    let (status, changed) = alice.post("/api/admin/settings", json!({"set": {"max_active_games": 1, "cost_limit_usd": 50}})).await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["current"]["cost_limit_usd"], 50.0);
    assert_eq!(changed["overridden"], json!(["cost_limit_usd", "max_active_games"]));
    assert_eq!(bob.post("/api/games", json!({"premise": "a cave"})).await.0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(alice.get("/api/admin").await.1["settings"]["max_active_games"], 1);
    // Wrong values change nothing; reset goes back to the environment's.
    assert_eq!(alice.post("/api/admin/settings", json!({"set": {"max_active_games": 5, "effort": "extreme"}})).await.0, StatusCode::BAD_REQUEST);
    let reset = http.post(format!("{}/api/admin/settings", server.base)).bearer_auth(&token).json(&json!({"reset": ["max_active_games"]})).send().await.unwrap();
    assert_eq!(reset.status(), StatusCode::OK);
    assert_eq!(bob.post("/api/games", json!({"premise": "a cave"})).await.0, StatusCode::CREATED);

    // Status says what's going on.
    let (status, report) = alice.get("/api/admin/status").await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["claude"]["cost_limit_usd"], 50.0);
    assert_eq!(report["claude"]["over_cost_limit"], false);
    assert!(report["uptime_secs"].is_i64() && report["last_hour"]["errors"].is_u64(), "{report}");
    assert_eq!(alice.get("/api/admin/errors?errors_only=true&minutes=60").await.0, StatusCode::OK);

    // Signing Bob out everywhere ends his session but leaves his account on.
    let (status, ended) = alice.post("/api/admin/users/2/sign-out", json!({})).await;
    assert_eq!((status, ended["sessions_ended"].as_u64()), (StatusCode::OK, Some(1)), "{ended}");
    assert_eq!(bob.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    let bob_again = sign_in(&server, "bob@example.com", None, false).await;
    assert_eq!(bob_again.get("/api/me").await.0, StatusCode::OK);
    assert_eq!(alice.post("/api/admin/users/999/sign-out", json!({})).await.0, StatusCode::NOT_FOUND);

    // Every change is in the audit log, with how it was made.
    alice.post(&format!("/api/admin/games/{slug}/end"), json!({})).await;
    let (_, audit) = alice.get("/api/admin/audit").await;
    let entries = audit["entries"].as_array().unwrap();
    let actions: Vec<&str> = entries.iter().map(|entry| entry["action"].as_str().unwrap()).collect();
    assert_eq!(actions, ["end_game", "sign_out_everywhere", "change_settings", "change_settings", "create_token"], "{audit}");
    assert_eq!(entries[0]["target"], format!("game {slug}"));
    assert_eq!(entries[0]["admin"], "alice@example.com");
    assert!(entries[2]["via"].as_str().unwrap().starts_with("token "), "{}", entries[2]);
    assert_eq!(entries[2]["detail"]["reset"], json!(["max_active_games"]));
    assert_eq!(entries[3]["via"], "page");
    assert_eq!(entries[3]["detail"]["after"]["max_active_games"], 1);
    let (_, older) = alice.get(&format!("/api/admin/audit?limit=2&before={}", entries[1]["id"])).await;
    assert_eq!(older["entries"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn admins_unstick_games_read_round_numbers_and_announce() {
    let admins = std::env::temp_dir().join(format!("dm-admins-powers-{}", std::process::id()));
    std::fs::write(&admins, "alice@example.com\n").unwrap();
    let file = admins.clone();
    let server = serve_with(move |config| config.admins_file = Some(file)).await;
    let (alice, slug, seq) = started_game(&server).await;
    let bob = sign_in(&server, "bob@example.com", Some("Bob"), false).await;
    for path in ["/api/admin/outliers", &format!("/api/admin/games/{slug}/stats")] {
        assert_eq!(bob.get(path).await.0, StatusCode::NOT_FOUND, "{path}");
    }
    assert_eq!(bob.post(&format!("/api/admin/games/{slug}/play"), json!({})).await.0, StatusCode::NOT_FOUND);

    // The opening in numbers, with what the checks found. The fake's opening moves a
    // Bob this game hasn't got, so its changes are refused and it tries again.
    let (status, stats) = alice.get(&format!("/api/admin/games/{slug}/stats")).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    let opening = &stats["stats"][0];
    assert_eq!((opening["round"].as_u64(), opening["played"].as_bool()), (Some(0), Some(true)), "{stats}");
    let requests = opening["requests"].as_u64().unwrap();
    assert!(requests > 1 && opening["refused"].as_u64() == Some(requests), "{stats}");
    assert_eq!(opening["output_tokens"].as_u64(), Some(100 * requests), "{stats}");
    assert!(opening["cost_usd"].as_f64().unwrap() > 0.0, "{stats}");
    assert!(opening["issues"].to_string().contains("the DM's notes are empty"), "{stats}");
    let (_, outliers) = alice.get("/api/admin/outliers?days=1").await;
    assert_eq!(outliers["totals"]["attempts"], 1, "{outliers}");
    assert_eq!(outliers["issues"][0]["game"], slug.as_str());
    assert_eq!(outliers["refused"][0]["game"], slug.as_str());

    // Nothing to play until someone acts; a game's own budget pauses it, and
    // lifting it lets an admin play the round at once.
    let (_, nothing) = alice.post(&format!("/api/admin/games/{slug}/play"), json!({})).await;
    assert_eq!(nothing["started"], false, "{nothing}");
    let (status, set) = alice.post(&format!("/api/admin/games/{slug}/budget"), json!({"cost_limit_usd": 0.001})).await;
    assert_eq!((status, set["cost_limit_usd"].as_f64()), (StatusCode::OK, Some(0.001)), "{set}");
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I walk on"})).await;
    let (_, seq) = alice.wait_for(&slug, "paused", seq).await;
    alice.post(&format!("/api/admin/games/{slug}/budget"), json!({"cost_limit_usd": null})).await;
    let (_, played) = alice.post(&format!("/api/admin/games/{slug}/play"), json!({})).await;
    assert_eq!(played["started"], true, "{played}");
    let (_, seq) = alice.wait_for(&slug, "round_played", seq).await;

    // The world can be put right between rounds, through checked changes.
    let (status, fixed) = alice.post(&format!("/api/admin/games/{slug}/world"), json!({"changes": [{"op": "set_hp", "id": "alice", "hp": 1}]})).await;
    assert_eq!(status, StatusCode::OK, "{fixed}");
    let (changed, seq) = alice.wait_for(&slug, "world_changed", seq).await;
    assert!(changed["payload"]["state"]["entities"].to_string().contains("\"hp\":1"), "{changed}");
    assert_eq!(alice.post(&format!("/api/admin/games/{slug}/world"), json!({"changes": [{"op": "move", "id": "nobody", "x": 1, "y": 1}]})).await.0, StatusCode::BAD_REQUEST);

    // A round undone: the game goes back to before it.
    assert_eq!(alice.post(&format!("/api/admin/games/{slug}/rewind"), json!({"round": 9})).await.0, StatusCode::BAD_REQUEST);
    let (status, rewound) = alice.post(&format!("/api/admin/games/{slug}/rewind"), json!({"round": 1})).await;
    assert_eq!(status, StatusCode::OK, "{rewound}");
    let (_, seq) = alice.wait_for(&slug, "rewound", seq).await;
    let (_, game) = alice.get(&format!("/api/games/{slug}")).await;
    assert_eq!(game["rounds"].as_array().unwrap().len(), 1, "only the opening is left");

    // An announcement reaches the game at once.
    assert_eq!(alice.post("/api/admin/announce", json!({"text": "  "})).await.0, StatusCode::BAD_REQUEST);
    let (_, told) = alice.post("/api/admin/announce", json!({"text": "Back in five minutes", "slug": slug})).await;
    assert_eq!(told["games"], 1);
    let (announced, _) = alice.wait_for(&slug, "announcement", seq).await;
    assert_eq!(announced["payload"]["text"], "Back in five minutes");

    // A player's own daily budget.
    let (status, _) = alice.post("/api/admin/users/2/budget", json!({"daily_cost_usd": 3.5})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(alice.get("/api/admin/users/2").await.1["user"]["daily_cost_usd"], 3.5);
    assert_eq!(alice.post("/api/admin/users/999/budget", json!({"daily_cost_usd": 1})).await.0, StatusCode::NOT_FOUND);

    let (_, audit) = alice.get("/api/admin/audit").await;
    let actions: Vec<&str> = audit["entries"].as_array().unwrap().iter().map(|entry| entry["action"].as_str().unwrap()).collect();
    assert_eq!(actions, ["set_player_budget", "announce", "rewind", "fix_world", "play_round", "set_game_budget", "set_game_budget"], "{audit}");
    std::fs::remove_file(admins).ok();
}

#[tokio::test]
async fn a_quiet_round_goes_to_the_quiet_model_and_the_opening_doesnt() {
    let admins = std::env::temp_dir().join(format!("dm-admins-quiet-{}", std::process::id()));
    std::fs::write(&admins, "alice@example.com\n").unwrap();
    let file = admins.clone();
    let server = serve_with(move |config| config.admins_file = Some(file)).await;
    let alice = sign_in(&server, "alice@example.com", Some("Alice"), false).await;
    let (status, set) = alice.post("/api/admin/settings", json!({"set": {"quiet_model": "claude-sonnet-5-5"}})).await;
    assert_eq!(status, StatusCode::OK, "{set}");
    assert_eq!(alice.post("/api/admin/settings", json!({"set": {"quiet_model": "gpt"}})).await.0, StatusCode::BAD_REQUEST);
    let (_, game) = alice.post("/api/games", json!({"premise": "a quiet road"})).await;
    let slug = game["slug"].as_str().unwrap().to_string();
    alice.post(&format!("/api/games/{slug}/start"), json!({})).await;
    let (_, seq) = alice.wait_for(&slug, "round_played", 0).await;
    assert_eq!(server.claude.lock().unwrap()[0]["model"], "claude-opus-5-5", "the opening is played with the main model");
    let before = server.claude.lock().unwrap().len();
    alice.post(&format!("/api/games/{slug}/actions"), json!({"text": "I walk on"})).await;
    alice.wait_for(&slug, "round_played", seq).await;
    assert_eq!(server.claude.lock().unwrap()[before]["model"], "claude-sonnet-5-5");
    std::fs::remove_file(admins).ok();
}

#[tokio::test]
async fn the_party_has_a_journal_and_strangers_dont() {
    let server = serve().await;
    let (alice, slug, _) = started_game(&server).await;
    let (status, journal) = alice.get(&format!("/api/games/{slug}/journal")).await;
    assert_eq!(status, StatusCode::OK, "{journal}");
    for list in ["people", "places", "things", "areas"] {
        assert!(journal[list].is_array(), "{list} in {journal}");
    }
    let stranger = sign_in(&server, "eve@example.com", Some("Eve"), false).await;
    assert_ne!(stranger.get(&format!("/api/games/{slug}/journal")).await.0, StatusCode::OK);
}
