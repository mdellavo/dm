//! Streamed Messages API responses, put back together.
//!
//! A streamed response arrives as server-sent events: the message's start, each
//! content block's start, pieces of it, and its end, then the stop reason and
//! usage. `Message` rebuilds from them the same JSON a response that wasn't
//! streamed would have been, so everything after it (continuing `pause_turn`,
//! running tools, the game log, pricing) doesn't know the difference. Blocks of
//! kinds it doesn't know are kept as they started, so they can still be sent back.

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value};

/// A response being rebuilt from its events.
#[derive(Default)]
pub struct Message {
    message: Value,
    blocks: Vec<Value>,
    /// Each block's input so far, as the JSON text it's streamed as, for blocks
    /// whose input streams (tool calls).
    inputs: Vec<Option<String>>,
    done: bool,
}

/// What an event changed that a caller might want to show as it happens.
pub enum Progress<'a> {
    /// A tool call's input so far, as unfinished JSON.
    ToolInput { name: &'a str, partial: &'a str },
}

impl Message {
    /// Applies one event's data. Returns what changed, if it's worth showing.
    pub fn apply(&mut self, event: &Value) -> Result<Option<Progress<'_>>> {
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => self.message = event["message"].clone(),
            "content_block_start" => {
                let index = index(event)?;
                let block = event["content_block"].clone();
                let streams_input = block.get("input").is_some();
                if self.blocks.len() <= index {
                    self.blocks.resize(index + 1, Value::Null);
                    self.inputs.resize(index + 1, None);
                }
                self.blocks[index] = block;
                self.inputs[index] = streams_input.then(String::new);
            }
            "content_block_delta" => {
                let index = index(event)?;
                let delta = &event["delta"];
                let block = self.blocks.get_mut(index).context("a delta came for a block that never started")?;
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => append(block, "text", &delta["text"]),
                    "thinking_delta" => append(block, "thinking", &delta["thinking"]),
                    "signature_delta" => block["signature"] = delta["signature"].clone(),
                    "citations_delta" => {
                        let citations = block.as_object_mut().context("a block isn't an object")?.entry("citations").or_insert_with(|| Value::Array(Vec::new()));
                        if let Some(citations) = citations.as_array_mut() {
                            citations.push(delta["citation"].clone());
                        }
                    }
                    "input_json_delta" => {
                        let partial = self.inputs.get_mut(index).and_then(Option::as_mut).context("input came for a block without any")?;
                        partial.push_str(delta["partial_json"].as_str().unwrap_or_default());
                        let name = self.blocks[index]["name"].as_str().unwrap_or_default();
                        return Ok(Some(Progress::ToolInput { name, partial: self.inputs[index].as_deref().unwrap_or_default() }));
                    }
                    other => tracing::debug!(delta = other, "ignored a kind of delta this doesn't know"),
                }
            }
            "content_block_stop" => {
                let index = index(event)?;
                if let Some(Some(partial)) = self.inputs.get(index) {
                    let input = if partial.trim().is_empty() { Value::Object(Map::new()) } else { serde_json::from_str(partial).context("a tool call's input wasn't JSON")? };
                    self.blocks[index]["input"] = input;
                }
            }
            "message_delta" => {
                if let (Some(message), Some(delta)) = (self.message.as_object_mut(), event["delta"].as_object()) {
                    message.extend(delta.clone());
                }
                if let (Some(usage), Some(more)) = (self.message["usage"].as_object_mut(), event["usage"].as_object()) {
                    usage.extend(more.iter().filter(|(_, value)| !value.is_null()).map(|(key, value)| (key.clone(), value.clone())));
                }
            }
            "message_stop" => self.done = true,
            "error" => bail!("Claude stopped partway: {}", event["error"]["message"].as_str().unwrap_or("an error with no message")),
            _ => {} // "ping", and anything new.
        }
        Ok(None)
    }

    /// The whole response, once the stream has ended properly.
    pub fn finish(mut self) -> Result<Value> {
        anyhow::ensure!(self.done, "the response stopped before it was finished");
        self.message["content"] = Value::Array(self.blocks);
        Ok(self.message)
    }
}

fn index(event: &Value) -> Result<usize> {
    event["index"].as_u64().map(|index| index as usize).context("an event had no block index")
}

fn append(block: &mut Value, field: &str, more: &Value) {
    let text = format!("{}{}", block[field].as_str().unwrap_or_default(), more.as_str().unwrap_or_default());
    block[field] = Value::String(text);
}

/// Splits server-sent events out of a byte stream as it arrives, giving each
/// event's data. Bytes are kept until an event is whole, so a character split
/// between chunks comes out right.
#[derive(Default)]
pub struct Events {
    buffer: Vec<u8>,
}

impl Events {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some(end) = find_end(&self.buffer) {
            let raw: Vec<u8> = self.buffer.drain(..end.0 + end.1).collect();
            let text = String::from_utf8_lossy(&raw[..end.0]).replace("\r\n", "\n");
            let data: Vec<&str> = text.lines().filter_map(|line| line.strip_prefix("data:")).map(|data| data.strip_prefix(' ').unwrap_or(data)).collect();
            if !data.is_empty() {
                events.push(data.join("\n"));
            }
        }
        events
    }
}

/// Where the first event ends, and how long its blank-line separator is.
fn find_end(buffer: &[u8]) -> Option<(usize, usize)> {
    let lf = buffer.windows(2).position(|window| window == b"\n\n").map(|at| (at, 2));
    let crlf = buffer.windows(4).position(|window| window == b"\r\n\r\n").map(|at| (at, 4));
    match (lf, crlf) {
        (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
        (found, None) | (None, found) => found,
    }
}

/// A whole response as the server-sent events it would have streamed as, with each
/// piece of text or input at most `piece` characters. For test doubles of the
/// Messages API.
pub fn as_events(message: &Value, piece: usize) -> Vec<String> {
    let piece = piece.max(1);
    let pieces = |text: &str| -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        chars.chunks(piece).map(|chunk| chunk.iter().collect()).collect()
    };
    let event = |value: Value| format!("event: {}\ndata: {value}\n\n", value["type"].as_str().unwrap_or_default());
    let mut start = message.clone();
    start["content"] = Value::Array(Vec::new());
    start["stop_reason"] = Value::Null;
    let mut events = vec![event(serde_json::json!({"type": "message_start", "message": start}))];
    for (index, block) in message["content"].as_array().into_iter().flatten().enumerate() {
        let mut empty = block.clone();
        let deltas: Vec<Value> = match block["type"].as_str() {
            Some("text") => {
                empty["text"] = Value::String(String::new());
                pieces(block["text"].as_str().unwrap_or_default()).into_iter().map(|text| serde_json::json!({"type": "text_delta", "text": text})).collect()
            }
            _ if block.get("input").is_some() => {
                empty["input"] = Value::Object(Map::new());
                pieces(&block["input"].to_string()).into_iter().map(|json| serde_json::json!({"type": "input_json_delta", "partial_json": json})).collect()
            }
            _ => Vec::new(),
        };
        events.push(event(serde_json::json!({"type": "content_block_start", "index": index, "content_block": empty})));
        events.extend(deltas.into_iter().map(|delta| event(serde_json::json!({"type": "content_block_delta", "index": index, "delta": delta}))));
        events.push(event(serde_json::json!({"type": "content_block_stop", "index": index})));
    }
    events.push(event(serde_json::json!({
        "type": "message_delta",
        "delta": {"stop_reason": message["stop_reason"], "stop_sequence": message["stop_sequence"]},
        "usage": message["usage"],
    })));
    events.push(event(serde_json::json!({"type": "message_stop"})));
    events
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A streamed reply with thinking, text and two tool calls, as its events.
    fn events() -> Vec<Value> {
        vec![
            json!({"type": "message_start", "message": {"id": "m", "type": "message", "role": "assistant", "model": "claude-opus-5-5", "content": [], "stop_reason": null, "usage": {"input_tokens": 10, "output_tokens": 1}}}),
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "Hmm, "}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "a wolf."}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig"}}),
            json!({"type": "content_block_stop", "index": 0}),
            json!({"type": "ping"}),
            json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}),
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "Rolling."}}),
            json!({"type": "content_block_stop", "index": 1}),
            json!({"type": "content_block_start", "index": 2, "content_block": {"type": "tool_use", "id": "t1", "name": "roll_dice", "input": {}}}),
            json!({"type": "content_block_stop", "index": 2}),
            json!({"type": "content_block_start", "index": 3, "content_block": {"type": "tool_use", "id": "t2", "name": "end_round", "input": {}}}),
            json!({"type": "content_block_delta", "index": 3, "delta": {"type": "input_json_delta", "partial_json": "{\"narration\": \"The wo"}}),
            json!({"type": "content_block_delta", "index": 3, "delta": {"type": "input_json_delta", "partial_json": "lf howls.\", \"summary\": \"s\"}"}}),
            json!({"type": "content_block_stop", "index": 3}),
            json!({"type": "message_delta", "delta": {"stop_reason": "tool_use", "stop_sequence": null}, "usage": {"output_tokens": 42, "input_tokens": null}}),
            json!({"type": "message_stop"}),
        ]
    }

    #[test]
    fn rebuilds_the_response_from_its_events() {
        let mut message = Message::default();
        let mut partials = Vec::new();
        for event in events() {
            if let Some(Progress::ToolInput { name, partial }) = message.apply(&event).unwrap() {
                partials.push(format!("{name}: {partial}"));
            }
        }
        assert_eq!(partials, ["end_round: {\"narration\": \"The wo", "end_round: {\"narration\": \"The wolf howls.\", \"summary\": \"s\"}"]);
        assert_eq!(
            message.finish().unwrap(),
            json!({
                "id": "m", "type": "message", "role": "assistant", "model": "claude-opus-5-5", "stop_reason": "tool_use", "stop_sequence": null,
                "usage": {"input_tokens": 10, "output_tokens": 42},
                "content": [
                    {"type": "thinking", "thinking": "Hmm, a wolf.", "signature": "sig"},
                    {"type": "text", "text": "Rolling."},
                    {"type": "tool_use", "id": "t1", "name": "roll_dice", "input": {}},
                    {"type": "tool_use", "id": "t2", "name": "end_round", "input": {"narration": "The wolf howls.", "summary": "s"}},
                ],
            })
        );
    }

    #[test]
    fn a_stream_that_stops_early_or_errors_is_a_failure() {
        let mut message = Message::default();
        for event in &events()[..10] {
            message.apply(event).unwrap();
        }
        assert!(message.finish().is_err());
        let mut message = Message::default();
        assert!(message.apply(&json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}})).is_err());
    }

    #[test]
    fn a_response_streams_and_comes_back_the_same() {
        let whole = json!({
            "id": "m", "type": "message", "role": "assistant", "model": "claude-opus-5-5", "stop_reason": "tool_use", "stop_sequence": null,
            "usage": {"input_tokens": 3, "output_tokens": 4},
            "content": [{"type": "text", "text": "Rolling — now."}, {"type": "tool_use", "id": "t", "name": "end_round", "input": {"narration": "It ends.", "summary": "s"}}],
        });
        let mut events = Events::default();
        let mut message = Message::default();
        for text in as_events(&whole, 3) {
            for data in events.push(text.as_bytes()) {
                message.apply(&serde_json::from_str(&data).unwrap()).unwrap();
            }
        }
        assert_eq!(message.finish().unwrap(), whole);
    }

    #[test]
    fn splits_events_across_chunks() {
        let stream = "event: a\ndata: {\"x\": \"é\"}\n\n: comment\n\nevent: b\r\ndata: 2\r\n\r\n".as_bytes();
        let mut events = Events::default();
        let mut seen = Vec::new();
        for byte in stream {
            seen.extend(events.push(std::slice::from_ref(byte)));
        }
        assert_eq!(seen, ["{\"x\": \"é\"}", "2"]);
    }
}
