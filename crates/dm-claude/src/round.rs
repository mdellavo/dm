//! Plays one round: a single Claude conversation that rolls real dice, changes the
//! world through checked tools, and ends with the narration.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use anyhow::Result;
use dm_engine::game::{Action, Game, Player, Round, first_sentence, round_prompt};
use dm_engine::state::GameState;
use dm_engine::tools::{Ending, RoundTools};
use serde_json::{Value, json};
use threatflux_anthropic_sdk::Client as Anthropic;

use crate::llm::{self, CompletionRequest, LocalTools};
use crate::throttle::Throttle;
use crate::usage::UsageTracker;

/// The label rounds' usage is recorded under.
pub const LABEL: &str = "dm";
/// Thinking counts toward this too.
const MAX_TOKENS: u32 = 8000;

/// What a round needs besides the game itself.
pub struct Dm<'a> {
    pub anthropic: &'a Anthropic,
    pub usage: &'a UsageTracker,
    pub rate_limit: &'a Throttle,
    pub model: &'a str,
}

/// A round that worked: how it ends, the world after it, and the dice rolled.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub ending: Ending,
    pub state: GameState,
    pub rolls: Vec<dm_engine::tools::Roll>,
}

/// A round's outcome, and the record of how it came about, kept whether it worked.
pub struct Played {
    /// The user turn Claude was given. The system prompt is `dm_engine::PROMPT`.
    pub prompt: String,
    pub outcome: Result<Outcome>,
    pub exchanges: Vec<llm::Exchange>,
    /// Every tool call, with its input and what it said back.
    pub calls: Vec<Value>,
}

impl Played {
    /// What the round cost, estimated from every response, whether or not it worked.
    pub fn cost_usd(&self) -> f64 {
        self.exchanges.iter().filter_map(|exchange| exchange.response.as_ref().ok()).map(crate::usage::response_cost_usd).sum()
    }

    /// The game log's entries for this round, in order: the prompt, each request
    /// and response, and each tool call. Only the first request keeps the system
    /// prompt and tool definitions, which every later one repeats.
    pub fn log_entries(&self, model: &str) -> Vec<(&'static str, Value)> {
        let mut entries = vec![("prompt", json!({"model": model, "max_tokens": MAX_TOKENS, "system": dm_engine::PROMPT, "user": self.prompt}))];
        entries.extend(self.exchanges.iter().enumerate().map(|(attempt, exchange)| ("api", api_entry(attempt, exchange))));
        entries.extend(self.calls.iter().map(|call| ("tool", call.clone())));
        entries
    }
}

/// The round's tools, as the Messages API loop runs them.
struct Tools<'a>(&'a RoundTools);

impl LocalTools for Tools<'_> {
    fn definitions(&self) -> Vec<Value> {
        self.0.definitions()
    }

    fn run<'a>(&'a self, name: &'a str, input: &'a Value) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
        Box::pin(std::future::ready(self.0.run(name, input)))
    }

    fn finished(&self) -> bool {
        self.0.ending.lock().expect("ending mutex poisoned").is_some()
    }
}

impl Dm<'_> {
    /// Plays the game's next round with this round's actions. Round 0 is the opening.
    pub async fn play(&self, game: &Game, players: &[Player], rounds: &[Round], actions: &[Action]) -> Played {
        let prompt = round_prompt(game, players, rounds, actions);
        let tools = RoundTools::new(game.state.clone());
        let exchanges = Mutex::new(Vec::new());
        let request = CompletionRequest {
            model: self.model,
            system: dm_engine::PROMPT,
            user: &prompt,
            cache: true,
            max_tokens: MAX_TOKENS,
            local_tools: Some(&Tools(&tools)),
            label: LABEL,
            exchanges: Some(&exchanges),
            ..Default::default()
        };
        let answered = llm::complete(self.anthropic, &request, self.usage, self.rate_limit).await;
        let ending = tools.ending.lock().expect("ending mutex poisoned").take();
        let outcome = (|| {
            // Once the round is ended there's often nothing left to say, which
            // `complete` treats as a failed reply. The ending is what counts.
            let text = match answered {
                Ok(text) => text,
                Err(_) if ending.is_some() => String::new(),
                Err(err) => return Err(err),
            };
            let ending = match ending {
                Some(ending) => ending,
                // It told the story without ending the round properly. The story still counts.
                None if !text.trim().is_empty() => {
                    Ending { narration: text.trim().to_string(), summary: first_sentence(text.trim()), game_over: false, suggestions: Vec::new() }
                }
                None => anyhow::bail!("the round ended without a story"),
            };
            Ok(Outcome {
                ending,
                state: tools.state.lock().expect("state mutex poisoned").clone(),
                rolls: tools.rolls.lock().expect("rolls mutex poisoned").clone(),
            })
        })();
        Played {
            prompt,
            outcome,
            exchanges: exchanges.into_inner().expect("exchanges mutex poisoned"),
            calls: tools.calls.into_inner().expect("calls mutex poisoned"),
        }
    }
}

fn api_entry(attempt: usize, exchange: &llm::Exchange) -> Value {
    let mut request = exchange.request.clone();
    if attempt > 0
        && let Some(request) = request.as_object_mut()
    {
        request.remove("system");
        request.remove("tools");
    }
    match &exchange.response {
        Ok(response) => json!({"attempt": attempt, "request": request, "response": response}),
        Err(error) => json!({"attempt": attempt, "request": request, "error": error}),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use axum::{Json, Router, extract::State, routing::post};
    use dm_engine::game::players;
    use dm_engine::tools::{END_ROUND, ROLL_DICE, UPDATE_STATE};
    use threatflux_anthropic_sdk::Config;

    use super::*;

    const MODEL: &str = crate::DEFAULT_MODEL;

    type Seen = Arc<Mutex<Vec<Value>>>;

    /// Answers each request with the next canned response, recording what it got.
    async fn serve(responses: Vec<Value>) -> (Anthropic, Seen) {
        async fn handler(State((seen, responses)): State<(Seen, Arc<Vec<Value>>)>, Json(body): Json<Value>) -> Json<Value> {
            let mut seen = seen.lock().unwrap();
            seen.push(body);
            Json(responses[seen.len() - 1].clone())
        }
        let seen: Seen = Arc::default();
        let app = Router::new().route("/v1/messages", post(handler)).with_state((Arc::clone(&seen), Arc::new(responses)));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let base_url = format!("http://127.0.0.1:{port}/").parse().unwrap();
        (Anthropic::new(Config::new("test-key").unwrap().with_base_url(base_url)), seen)
    }

    fn response(content: Value, stop_reason: &str) -> Value {
        json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": MODEL, "content": content,
            "stop_reason": stop_reason, "stop_sequence": null, "usage": {"input_tokens": 100, "output_tokens": 100},
        })
    }

    fn tool(id: &str, name: &str, input: Value) -> Value {
        json!({"type": "tool_use", "id": id, "name": name, "input": input})
    }

    fn party() -> Vec<Player> {
        players(&[("u1".to_string(), "Alice".to_string()), ("u2".to_string(), "Bob".to_string())])
    }

    fn game() -> Game {
        Game { round: 1, ..Game::new("cave-xxxx".to_string(), "a cave".to_string(), &party()) }
    }

    async fn play(anthropic: &Anthropic, usage: &UsageTracker) -> Played {
        let throttle = Throttle::new(Duration::from_secs(60));
        let dm = Dm { anthropic, usage, rate_limit: &throttle, model: MODEL };
        dm.play(&game(), &party(), &[], &[Action::new("u1", "attack the wolf", 0)]).await
    }

    #[tokio::test]
    async fn plays_a_round_with_dice_changes_and_an_ending() {
        let (anthropic, seen) = serve(vec![
            response(
                json!([
                    tool("t1", ROLL_DICE, json!({"dice": "1d20+2", "reason": "Alice attacks the wolf"})),
                    tool("t2", UPDATE_STATE, json!({"changes": [{"op": "move", "id": "alice", "x": 3, "y": 3}]})),
                    // A refused change goes back to Claude, without spoiling the round.
                    tool("t3", UPDATE_STATE, json!({"changes": [{"op": "move", "id": "alice", "x": 99, "y": 3}]})),
                ]),
                "tool_use",
            ),
            response(json!([tool("t4", END_ROUND, json!({"narration": "The wolf yelps and flees.", "summary": "the party drove off a wolf"}))]), "tool_use"),
        ])
        .await;
        let usage = UsageTracker::new(None);
        let played = play(&anthropic, &usage).await;
        assert!(played.prompt.contains("[Alice] attack the wolf"), "{}", played.prompt);
        let log = played.log_entries(MODEL);
        let Played { exchanges, calls, outcome, .. } = played;
        let Outcome { ending, state, rolls } = outcome.unwrap();

        assert_eq!((ending.narration.as_str(), ending.summary.as_str(), ending.game_over), ("The wolf yelps and flees.", "the party drove off a wolf", false));
        let alice = state.entity("alice").unwrap();
        assert_eq!((alice.x, alice.y), (3, 3));
        assert_eq!(rolls.len(), 1);
        assert!(rolls[0].to_string().starts_with("Alice attacks the wolf: 1d20+2 → "), "{rolls:?}");

        let seen = seen.lock().unwrap();
        // Ending the round ends the conversation: no third request for a recap.
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0]["model"], MODEL);
        let names: Vec<&str> = seen[0]["tools"].as_array().unwrap().iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert_eq!(names, [ROLL_DICE, UPDATE_STATE, END_ROUND]);
        assert!(seen[0]["system"].to_string().contains("Dungeon Master"));
        let results = seen[1]["messages"].as_array().unwrap().last().unwrap()["content"].clone();
        assert_eq!(results[2]["is_error"], true, "{results}");
        assert!(usage.snapshot().by_label.contains_key(LABEL));

        assert_eq!(exchanges.len(), 2);
        // Two responses, each 100 tokens in and out on Opus 5.5 ($4 and $20 a million).
        let cost = Played { prompt: String::new(), outcome: Err(anyhow::anyhow!("unused")), exchanges: exchanges.clone(), calls: Vec::new() }.cost_usd();
        assert!((cost - 0.0048).abs() < 1e-9, "{cost}");
        let tools_called: Vec<(&str, bool)> = calls.iter().map(|call| (call["tool"].as_str().unwrap(), call["refused"].as_bool().unwrap())).collect();
        assert_eq!(tools_called, [(ROLL_DICE, false), (UPDATE_STATE, false), (UPDATE_STATE, true), (END_ROUND, false)]);
        assert!(calls[2]["output"].as_str().unwrap().contains("off the"), "{}", calls[2]);

        // The log: the prompt, two requests, then four tool calls. Only the first
        // request keeps the system prompt and tools.
        let kinds: Vec<&str> = log.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, ["prompt", "api", "api", "tool", "tool", "tool", "tool"]);
        assert!(log[1].1["request"].get("system").is_some() && log[1].1["request"].get("tools").is_some());
        assert!(log[2].1["request"].get("system").is_none() && log[2].1["request"].get("tools").is_none());
        assert_eq!(log[2].1["response"]["stop_reason"], "tool_use");
    }

    #[tokio::test]
    async fn a_refused_change_beside_the_ending_gets_fixed() {
        let ending = tool("e", END_ROUND, json!({"narration": "You step inside.", "summary": "the party went in"}));
        let (anthropic, seen) = serve(vec![
            response(json!([tool("a", UPDATE_STATE, json!({"changes": [{"op": "move", "id": "alice", "x": 99, "y": 0}]})), ending]), "tool_use"),
            response(json!([tool("b", UPDATE_STATE, json!({"changes": [{"op": "move", "id": "alice", "x": 1, "y": 0}]}))]), "tool_use"),
        ])
        .await;
        let outcome = play(&anthropic, &UsageTracker::new(None)).await.outcome.unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!((outcome.state.entity("alice").unwrap().x, outcome.ending.summary.as_str()), (1, "the party went in"));
    }

    #[tokio::test]
    async fn a_story_without_an_ending_still_counts() {
        let usage = UsageTracker::new(None);
        let (anthropic, _) = serve(vec![response(json!([{"type": "text", "text": "The cave is dark. Something moves."}]), "end_turn")]).await;
        let ending = play(&anthropic, &usage).await.outcome.unwrap().ending;
        assert_eq!((ending.narration.as_str(), ending.summary.as_str()), ("The cave is dark. Something moves.", "The cave is dark."));

        // A failed round still keeps what was sent and what came back.
        let (anthropic, _) = serve(vec![response(json!([{"type": "text", "text": " "}]), "end_turn")]).await;
        let failed = play(&anthropic, &usage).await;
        assert!(failed.outcome.is_err());
        assert_eq!(failed.exchanges.len(), 1);
    }
}
