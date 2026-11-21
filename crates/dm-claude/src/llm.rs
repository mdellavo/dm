//! The one place that talks to the Messages API.
//!
//! Requests and responses are handled as raw JSON rather than through the SDK's
//! typed `MessageBuilder`/`MessageResponse`: `pause_turn` continuations must send
//! the assistant's content back byte-for-byte (including thinking and server-tool
//! blocks the SDK's types don't model), and newer request fields (`output_config`,
//! `fallbacks`) aren't in the builder.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::{Value, json};
use threatflux_anthropic_sdk::Client as Anthropic;
use threatflux_anthropic_sdk::models::Usage;
use threatflux_anthropic_sdk::types::{HttpMethod, RequestOptions};

use crate::stream;
use crate::throttle::{Throttle, is_rate_limited};
use crate::usage::UsageTracker;

/// Server-side refusal fallback. Only sent for models that accept it.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// A web-searching reply can legitimately take far longer than the SDK's 60s default.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

/// How many times a turn is continued, for `pause_turn` or local tool calls, before
/// giving up and using what came back.
const MAX_CONTINUATIONS: usize = 6;

/// Shown when the model declines and no fallback rescued the request.
pub const REFUSAL_REPLY: &str = "Yeah, I'm not touching that one.";

/// Appended to a reply that ran out of tokens, so it doesn't just stop mid-sentence.
const TRUNCATED_SUFFIX: &str = " … (ran out of room there)";

/// Tools run here, as opposed to server tools Anthropic runs.
pub trait LocalTools: Sync {
    fn definitions(&self) -> Vec<Value>;
    /// Runs a tool, returning its result or an error for the model to read.
    fn run<'a>(&'a self, name: &'a str, input: &'a Value) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>>;
    /// True once the tools have everything they need, like a round that has been
    /// ended. The reply then stops without another request, which would only buy
    /// a recap nobody reads, unless a call in the same batch failed.
    fn finished(&self) -> bool {
        false
    }
}

/// Told a tool call's name and its input so far, as unfinished JSON.
pub type OnToolInput<'a> = &'a (dyn Fn(&str, &str) + Sync);

#[derive(Default)]
pub struct CompletionRequest<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub user: &'a str,
    /// Caches the tools, system prompt, and `stable_context`. Only for calls whose
    /// system prompt doesn't change and that repeat often enough to pay back the
    /// write premium. A prefix under the model's minimum is silently not cached.
    pub cache: bool,
    /// Sent ahead of `user` and cached with the prefix, for context that stays the
    /// same from one request to the next.
    pub stable_context: &'a str,
    /// Thinking counts toward this on current models, so it must leave room for both.
    pub max_tokens: u32,
    /// `output_config.effort`; `None` keeps the model's default.
    pub effort: Option<&'a str>,
    pub local_tools: Option<&'a dyn LocalTools>,
    /// Label the call is recorded under in `UsageTracker`.
    pub label: &'a str,
    /// Collects every request sent and what came back, for callers that keep a
    /// record of their calls, like the game log.
    pub exchanges: Option<&'a Mutex<Vec<Exchange>>>,
    /// Streams the response, and is told each local tool call's input as it's
    /// written: the tool's name and its input so far, as unfinished JSON.
    pub on_tool_input: Option<OnToolInput<'a>>,
}

/// One request to the Messages API and its response, or the error in its place.
#[derive(Debug, Clone)]
pub struct Exchange {
    pub request: Value,
    pub response: Result<Value, String>,
}

/// Sends a Messages API request, records its usage, and returns the raw response.
pub async fn send(
    client: &Anthropic,
    body: Value,
    beta: Option<&str>,
    label: &str,
    usage_tracker: &UsageTracker,
    rate_limit: &Throttle,
) -> Result<Value> {
    let mut headers = HashMap::new();
    if let Some(beta) = beta {
        headers.insert("anthropic-beta".to_string(), beta.to_string());
    }
    let options = RequestOptions { headers, timeout: Some(REQUEST_TIMEOUT), ..Default::default() };

    let response: Value = match client.request(HttpMethod::Post, "/messages", Some(body.clone()), Some(options)).await {
        Ok(response) => response,
        Err(err) => {
            if is_rate_limited(&err) {
                rate_limit.note_rate_limited();
            }
            usage_tracker.record_failure(&err.to_string());
            return Err(anyhow::Error::new(err).context("request to Claude failed"));
        }
    };

    // A fallback can answer on a different model than requested, so price what ran.
    let model = response["model"].as_str().or(body["model"].as_str()).unwrap_or_default();
    let usage: Usage = serde_json::from_value(response["usage"].clone()).context("failed to parse usage")?;
    usage_tracker.record(label, model, &usage);

    Ok(response)
}

/// HTTP statuses worth trying again: rate limits, overload, and passing trouble.
const RETRY_STATUSES: [u16; 6] = [429, 500, 502, 503, 504, 529];
/// Attempts at a streamed request before giving up.
const STREAM_ATTEMPTS: u32 = 3;

/// Like `send`, but streamed: `on_tool_input` is told each tool call's input as it
/// arrives, and the response is put back together as `send` would have returned
/// it. Requests refused before anything streams are tried again a couple of times,
/// as `send`'s client does.
pub async fn send_streaming(
    client: &Anthropic,
    mut body: Value,
    beta: Option<&str>,
    label: &str,
    usage_tracker: &UsageTracker,
    rate_limit: &Throttle,
    on_tool_input: OnToolInput<'_>,
) -> Result<Value> {
    body["stream"] = json!(true);
    let mut attempt = 0;
    loop {
        attempt += 1;
        let retry = attempt < STREAM_ATTEMPTS;
        let mut headers = HashMap::new();
        if let Some(beta) = beta {
            headers.insert("anthropic-beta".to_string(), beta.to_string());
        }
        let options = RequestOptions { headers, timeout: Some(REQUEST_TIMEOUT), ..Default::default() };
        let response = match client.request_stream(HttpMethod::Post, "/messages", Some(body.clone()), Some(options)).await {
            Ok(response) => response,
            Err(err) => {
                usage_tracker.record_failure(&err.to_string());
                return Err(anyhow::Error::new(err).context("request to Claude failed"));
            }
        };
        let status = response.status().as_u16();
        if !response.status().is_success() {
            if status == 429 {
                rate_limit.note_rate_limited();
            }
            let text = response.text().await.unwrap_or_default();
            let message = serde_json::from_str::<Value>(&text).ok().and_then(|error| error["error"]["message"].as_str().map(str::to_string)).unwrap_or(text);
            if RETRY_STATUSES.contains(&status) && retry {
                tracing::warn!(status, attempt, "Claude refused a streamed request; trying again");
                tokio::time::sleep(Duration::from_secs(u64::from(attempt) * 2)).await;
                continue;
            }
            let error = format!("Claude answered {status}: {message}");
            usage_tracker.record_failure(&error);
            anyhow::bail!(error);
        }

        let streamed = response.headers().get("content-type").and_then(|value| value.to_str().ok()).is_some_and(|value| value.starts_with("text/event-stream"));
        let message = if streamed {
            // Read to the end, telling `on_tool_input` as tool calls are written.
            let mut response = response;
            let mut events = stream::Events::default();
            let mut message = stream::Message::default();
            let mut read = async || -> Result<Value> {
                while let Some(chunk) = response.chunk().await.context("Claude's answer was cut off")? {
                    for data in events.push(&chunk) {
                        let event: Value = serde_json::from_str(&data).context("an event from Claude wasn't JSON")?;
                        if let Some(stream::Progress::ToolInput { name, partial }) = message.apply(&event)? {
                            on_tool_input(name, partial);
                        }
                    }
                }
                std::mem::take(&mut message).finish()
            };
            read().await
        } else {
            response.json::<Value>().await.context("Claude's answer wasn't JSON")
        };
        let message = match message {
            Ok(message) => message,
            // A stream can break partway, as when Claude is overloaded. The reply
            // is asked for again from the start; what streamed is shown again.
            // The tokens the broken one used aren't known, so they aren't counted.
            Err(err) if retry => {
                tracing::warn!(err = format!("{err:#}"), attempt, "a streamed reply broke off; trying again");
                tokio::time::sleep(Duration::from_secs(u64::from(attempt) * 2)).await;
                continue;
            }
            Err(err) => {
                usage_tracker.record_failure(&format!("{err:#}"));
                return Err(err);
            }
        };
        let model = message["model"].as_str().or(body["model"].as_str()).unwrap_or_default();
        let usage: Usage = serde_json::from_value(message["usage"].clone()).context("failed to parse usage")?;
        usage_tracker.record(label, model, &usage);
        return Ok(message);
    }
}

/// Runs a completion through to a finished reply: resumes
/// `pause_turn`, and turns refusals and token cutoffs into text instead of
/// silently posting nothing or half a sentence. Local tool calls are run and
/// answered here too.
pub async fn complete(
    client: &Anthropic,
    request: &CompletionRequest<'_>,
    usage_tracker: &UsageTracker,
    rate_limit: &Throttle,
) -> Result<String> {
    let mut body = build_body(request);
    let beta = supports_fallback(request.model).then_some(FALLBACK_BETA);

    for attempt in 0..=MAX_CONTINUATIONS {
        let sent = match request.on_tool_input {
            Some(on_tool_input) => send_streaming(client, body.clone(), beta, request.label, usage_tracker, rate_limit, on_tool_input).await,
            None => send(client, body.clone(), beta, request.label, usage_tracker, rate_limit).await,
        };
        if let Some(exchanges) = request.exchanges {
            let response = sent.as_ref().map(Clone::clone).map_err(|err| format!("{err:#}"));
            exchanges.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(Exchange { request: body.clone(), response });
        }
        let response = sent?;
        let content = response["content"].as_array().cloned().unwrap_or_default();
        let stop_reason = response["stop_reason"].as_str().unwrap_or_default();

        let tool_results = match (stop_reason, request.local_tools) {
            ("tool_use", Some(tools)) => Some(run_local_tools(&content, tools).await),
            _ => None,
        };

        // Done, unless something in this batch failed: then the model hears why and
        // gets to fix it, even though it said it was done in the same breath.
        let failed = tool_results.as_ref().is_some_and(|results| results.iter().any(|result| result["is_error"] == true));
        if tool_results.is_some() && !failed && request.local_tools.is_some_and(|tools| tools.finished()) {
            return Ok(final_text(&content));
        }

        if (stop_reason == "pause_turn" || tool_results.is_some()) && attempt < MAX_CONTINUATIONS {
            let messages = body["messages"].as_array_mut().context("messages is not an array")?;
            messages.push(json!({"role": "assistant", "content": content}));
            if let Some(results) = tool_results {
                messages.push(json!({"role": "user", "content": results}));
            }
            // Each continuation resends everything, so the whole conversation is
            // worth caching.
            if request.cache {
                body["cache_control"] = cache_marker();
            }
            continue;
        }

        return finish_reply(&content, stop_reason);
    }

    unreachable!("the loop's last attempt always returns")
}

/// One `tool_result` for every local tool call in `content`, sent back together.
async fn run_local_tools(content: &[Value], tools: &dyn LocalTools) -> Vec<Value> {
    let mut results = Vec::new();
    for block in content.iter().filter(|block| block["type"] == "tool_use") {
        let name = block["name"].as_str().unwrap_or_default();
        let (result, is_error) = match tools.run(name, &block["input"]).await {
            Ok(result) => (result, false),
            Err(error) => (error, true),
        };
        results.push(json!({"type": "tool_result", "tool_use_id": block["id"], "content": result, "is_error": is_error}));
    }
    results
}

fn cache_marker() -> Value {
    json!({"type": "ephemeral"})
}

fn user_content(request: &CompletionRequest<'_>) -> Value {
    if request.stable_context.is_empty() {
        return json!(request.user);
    }
    let mut blocks = Vec::new();
    if !request.stable_context.is_empty() {
        let mut block = json!({"type": "text", "text": request.stable_context});
        if request.cache {
            block["cache_control"] = cache_marker();
        }
        blocks.push(block);
    }
    blocks.push(json!({"type": "text", "text": request.user}));
    json!(blocks)
}

fn tool_definitions(request: &CompletionRequest<'_>) -> Vec<Value> {
    request.local_tools.map(LocalTools::definitions).unwrap_or_default()
}

fn build_body(request: &CompletionRequest<'_>) -> Value {
    let mut body = json!({
        "model": request.model,
        "max_tokens": request.max_tokens,
        "system": request.system,
        "messages": [{"role": "user", "content": user_content(request)}],
    });
    if request.cache {
        // The prefix a reply can always read, whatever happens to the history after it.
        body["system"] = json!([{"type": "text", "text": request.system, "cache_control": cache_marker()}]);
        // With tools, a reply nearly always calls one and the conversation goes on,
        // resending this message: caching it now means paying for it once, not
        // again as a cache write on the next request.
        if request.local_tools.is_some() {
            body["cache_control"] = cache_marker();
        }
    }
    if let Some(effort) = request.effort {
        body["output_config"] = json!({"effort": effort});
    }
    let tools = tool_definitions(request);
    if !tools.is_empty() {
        body["tools"] = json!(tools);
    }
    if supports_fallback(request.model) {
        body["fallbacks"] = json!("default");
    }
    body
}

fn supports_fallback(model: &str) -> bool {
    matches!(model, "claude-opus-5-5" | "claude-sonnet-5-5")
}

/// Turns a finished response's content into the text to post.
fn finish_reply(content: &[Value], stop_reason: &str) -> Result<String> {
    if stop_reason == "refusal" {
        return Ok(REFUSAL_REPLY.to_string());
    }

    let text = final_text(content);
    if stop_reason == "max_tokens" {
        anyhow::ensure!(!text.is_empty(), "response hit max_tokens before producing any text");
        return Ok(format!("{}{TRUNCATED_SUFFIX}", text.trim_end()));
    }
    anyhow::ensure!(!text.is_empty(), "response had no text (stop_reason: {stop_reason})");
    Ok(text)
}

/// The answer text: the text blocks after the last tool activity, so "let me look
/// that up" narration before a tool call isn't kept. Blocks are concatenated with
/// nothing between them because citations split one sentence across several
/// blocks. Reads by block type, since thinking blocks can come first.
fn final_text(content: &[Value]) -> String {
    let is_text = |block: &Value| block["type"] == "text";
    let is_thinking = |block: &Value| matches!(block["type"].as_str(), Some("thinking" | "redacted_thinking"));

    let start = content.iter().rposition(|block| !is_text(block) && !is_thinking(block)).map_or(0, |index| index + 1);

    content[start..]
        .iter()
        .filter(|block| is_text(block))
        .filter_map(|block| block["text"].as_str())
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Value {
        json!({"type": "text", "text": value})
    }

    #[test]
    fn final_text_drops_narration_before_a_search() {
        let content = vec![
            text("let me check that"),
            json!({"type": "server_tool_use", "id": "1", "name": "web_search", "input": {}}),
            json!({"type": "web_search_tool_result", "tool_use_id": "1", "content": []}),
            text("the answer"),
        ];
        assert_eq!(final_text(&content), "the answer");
    }

    #[test]
    fn final_text_keeps_a_cited_sentence_whole() {
        let content = vec![text("It launched "), text("in 2024"), text(" in the US.")];
        assert_eq!(final_text(&content), "It launched in 2024 in the US.");
    }

    #[test]
    fn final_text_skips_leading_thinking_blocks() {
        let content = vec![json!({"type": "thinking", "thinking": "", "signature": "x"}), text("hello")];
        assert_eq!(final_text(&content), "hello");
    }

    #[test]
    fn finish_reply_flags_truncation_instead_of_stopping_mid_sentence() {
        let reply = finish_reply(&[text("the first half of ")], "max_tokens").unwrap();
        assert_eq!(reply, format!("the first half of{TRUNCATED_SUFFIX}"));
    }

    #[test]
    fn finish_reply_is_an_error_when_thinking_used_every_token() {
        let content = vec![json!({"type": "thinking", "thinking": "", "signature": "x"})];
        assert!(finish_reply(&content, "max_tokens").is_err());
    }

    #[test]
    fn finish_reply_answers_a_refusal_without_reading_content() {
        assert_eq!(finish_reply(&[], "refusal").unwrap(), REFUSAL_REPLY);
    }

    #[test]
    fn build_body_marks_the_system_prompt_and_stable_context_for_caching() {
        let body = build_body(&CompletionRequest {
            system: "s",
            stable_context: "old history",
            user: "new message",
            cache: true,
            ..Default::default()
        });

        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["text"], "old history");
        assert_eq!(content[0]["cache_control"]["type"], "ephemeral");
        assert_eq!(content[1], json!({"type": "text", "text": "new message"}));
        assert!(body.get("cache_control").is_none(), "the first request's tail is unique to it");
    }

    #[test]
    fn build_body_leaves_uncached_calls_alone() {
        let body = build_body(&CompletionRequest { system: "s", user: "u", ..Default::default() });
        assert_eq!(body["system"], "s");
        assert_eq!(body["messages"][0]["content"], "u");
    }

    #[test]
    fn build_body_omits_fallback_and_tools_for_cheap_plain_calls() {
        let body = build_body(&CompletionRequest {
            model: "claude-haiku-5-5",
            system: "s",
            user: "u",
            max_tokens: 100,
            label: "summary",
            ..Default::default()
        });
        assert!(body.get("fallbacks").is_none());
        assert!(body.get("tools").is_none());
        assert!(body.get("output_config").is_none());
    }

    mod against_a_fake_server {
        use std::sync::{Arc, Mutex};

        use axum::{Json, Router, extract::State, http::HeaderMap, routing::post};
        use threatflux_anthropic_sdk::Config;

        use super::*;

        type Seen = Arc<Mutex<Vec<(Option<String>, Value)>>>;

        /// Answers each request with the next canned response, recording what it got.
        async fn serve(responses: Vec<Value>) -> (Anthropic, Seen) {
            let seen: Seen = Arc::default();
            let state = (Arc::clone(&seen), Arc::new(responses));

            async fn handler(
                State((seen, responses)): State<(Seen, Arc<Vec<Value>>)>,
                headers: HeaderMap,
                Json(body): Json<Value>,
            ) -> Json<Value> {
                let beta = headers.get("anthropic-beta").map(|value| value.to_str().unwrap().to_string());
                let mut seen = seen.lock().unwrap();
                seen.push((beta, body));
                Json(responses[seen.len() - 1].clone())
            }

            let app = Router::new().route("/v1/messages", post(handler)).with_state(state);
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

            let base_url = format!("http://127.0.0.1:{port}/").parse().unwrap();
            (Anthropic::new(Config::new("test-key").unwrap().with_base_url(base_url)), seen)
        }

        fn response(content: Value, stop_reason: &str, model: &str) -> Value {
            json!({
                "id": "msg_1",
                "type": "message",
                "role": "assistant",
                "model": model,
                "content": content,
                "stop_reason": stop_reason,
                "stop_sequence": null,
                "usage": {"input_tokens": 1000, "output_tokens": 1000},
            })
        }

        fn tracker(_label: &str) -> UsageTracker {
            UsageTracker::new(None)
        }

        fn request() -> CompletionRequest<'static> {
            CompletionRequest {
                model: "claude-opus-5-5",
                system: "system",
                user: "question",
                max_tokens: 8000,
                effort: Some("medium"),
                label: "chat",
                ..Default::default()
            }
        }

        struct EchoTool;

        impl LocalTools for EchoTool {
            fn definitions(&self) -> Vec<Value> {
                vec![json!({"name": "echo", "description": "d", "input_schema": {"type": "object"}})]
            }

            fn run<'a>(&'a self, _name: &'a str, input: &'a Value) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
                let result = input["text"].as_str().map(String::from).ok_or_else(|| "text is required".to_string());
                Box::pin(std::future::ready(result))
            }
        }

        #[tokio::test]
        async fn runs_local_tools_and_returns_every_result_together() {
            let calls = json!([
                {"type": "tool_use", "id": "a", "name": "echo", "input": {"text": "hi"}},
                {"type": "tool_use", "id": "b", "name": "echo", "input": {}},
            ]);
            let (client, seen) = serve(vec![
                response(calls.clone(), "tool_use", "claude-opus-5-5"),
                response(json!([{"type": "text", "text": "done"}]), "end_turn", "claude-opus-5-5"),
            ])
            .await;

            let request = CompletionRequest { local_tools: Some(&EchoTool), ..request() };
            let usage = tracker("tools");
            let reply = complete(&client, &request, &usage, &Throttle::new(Duration::from_secs(1))).await.unwrap();

            assert_eq!(reply, "done");
            let seen = seen.lock().unwrap();
            let names: Vec<_> = seen[0].1["tools"].as_array().unwrap().iter().map(|tool| tool["name"].clone()).collect();
            assert_eq!(names, vec![json!("echo")]);
            assert_eq!(seen[1].1["messages"][1], json!({"role": "assistant", "content": calls}));
            assert_eq!(
                seen[1].1["messages"][2]["content"],
                json!([
                    {"type": "tool_result", "tool_use_id": "a", "content": "hi", "is_error": false},
                    {"type": "tool_result", "tool_use_id": "b", "content": "text is required", "is_error": true},
                ])
            );
        }

        struct FinishingTool;

        impl LocalTools for FinishingTool {
            fn definitions(&self) -> Vec<Value> {
                vec![json!({"name": "finish", "description": "d", "input_schema": {"type": "object"}})]
            }

            fn run<'a>(&'a self, _name: &'a str, _input: &'a Value) -> Pin<Box<dyn Future<Output = Result<String, String>> + Send + 'a>> {
                Box::pin(std::future::ready(Ok("done".to_string())))
            }

            fn finished(&self) -> bool {
                true
            }
        }

        #[tokio::test]
        async fn stops_without_another_request_once_the_tools_are_finished() {
            let calls = json!([{"type": "text", "text": "wrapping up"}, {"type": "tool_use", "id": "a", "name": "finish", "input": {}}]);
            let (client, seen) = serve(vec![response(calls, "tool_use", "claude-opus-5-5")]).await;

            let request = CompletionRequest { local_tools: Some(&FinishingTool), ..request() };
            let reply = complete(&client, &request, &tracker("finish"), &Throttle::new(Duration::from_secs(1))).await.unwrap();

            assert_eq!(reply, "");
            assert_eq!(seen.lock().unwrap().len(), 1);
        }

        #[tokio::test]
        async fn resumes_a_paused_turn_sending_its_content_back_unchanged() {
            let paused = json!([{"type": "thinking", "thinking": "", "signature": "sig"}]);
            let (client, seen) = serve(vec![
                response(paused.clone(), "pause_turn", "claude-opus-5-5"),
                response(json!([{"type": "text", "text": "the answer"}]), "end_turn", "claude-opus-5-5"),
            ])
            .await;
            let usage = tracker("pause");

            let reply = complete(&client, &request(), &usage, &Throttle::new(Duration::from_secs(1))).await.unwrap();

            assert_eq!(reply, "the answer");
            let seen = seen.lock().unwrap();
            assert_eq!(seen.len(), 2);
            assert_eq!(seen[1].1["messages"][1], json!({"role": "assistant", "content": paused}));
            assert_eq!(usage.snapshot().overall.request_count, 2);
        }

        #[tokio::test]
        async fn a_continuation_caches_the_whole_conversation() {
            let paused = response(json!([{"type": "text", "text": "working"}]), "pause_turn", "claude-opus-5-5");
            let done = response(json!([{"type": "text", "text": "done"}]), "end_turn", "claude-opus-5-5");
            let (client, seen) = serve(vec![paused, done]).await;

            let cached = CompletionRequest { cache: true, ..request() };
            complete(&client, &cached, &tracker("cache"), &Throttle::new(Duration::from_secs(1))).await.unwrap();

            let seen = seen.lock().unwrap();
            assert!(seen[0].1.get("cache_control").is_none());
            assert_eq!(seen[1].1["cache_control"]["type"], "ephemeral");
        }

        #[tokio::test]
        async fn a_request_with_tools_caches_its_message_from_the_start() {
            let calls = response(json!([{"type": "tool_use", "id": "t1", "name": "finish", "input": {}}]), "tool_use", "claude-opus-5-5");
            let (client, seen) = serve(vec![calls]).await;

            let cached = CompletionRequest { cache: true, local_tools: Some(&FinishingTool), ..request() };
            complete(&client, &cached, &tracker("tools"), &Throttle::new(Duration::from_secs(1))).await.unwrap();

            let seen = seen.lock().unwrap();
            assert_eq!(seen[0].1["cache_control"]["type"], "ephemeral", "the continuation will read it back");
        }

        #[tokio::test]
        async fn sends_the_fallback_beta_only_for_models_that_take_it() {
            let done = response(json!([{"type": "text", "text": "ok"}]), "end_turn", "claude-haiku-5-5");
            let (client, seen) = serve(vec![done.clone(), done]).await;
            let usage = tracker("beta");
            let throttle = Throttle::new(Duration::from_secs(1));

            complete(&client, &request(), &usage, &throttle).await.unwrap();
            let cheap = CompletionRequest { model: "claude-haiku-5-5", ..request() };
            complete(&client, &cheap, &usage, &throttle).await.unwrap();

            let seen = seen.lock().unwrap();
            assert_eq!(seen[0].0.as_deref(), Some(FALLBACK_BETA));
            assert_eq!(seen[1].0, None);
        }

        #[tokio::test]
        async fn prices_the_model_that_actually_answered() {
            let (client, _seen) =
                serve(vec![response(json!([{"type": "text", "text": "ok"}]), "end_turn", "claude-haiku-5-5")]).await;
            let usage = tracker("price");

            complete(&client, &request(), &usage, &Throttle::new(Duration::from_secs(1))).await.unwrap();

            // 1,000 tokens each way at Haiku 5.5's $0.10/$0.50, not Opus 5.5's rates.
            let cost = usage.snapshot().overall.estimated_cost_usd;
            assert!((cost - 0.0006).abs() < 1e-9, "{cost}");
        }
    }
}
