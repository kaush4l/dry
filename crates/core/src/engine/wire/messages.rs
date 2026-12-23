//! The messages API: a list of messages that take turns, user then assistant,
//! each holding blocks of text, tool calls or tool results.
//!
//! | plain part | here |
//! |---|---|
//! | the prompt | `system`, apart from the messages |
//! | the person's words | a `user` message with a `text` block |
//! | the model's answer | an `assistant` message: a `text` block, a `tool_use` block per call |
//! | a tool's result | a `tool_result` block in a `user` message, with `is_error` when it failed |
//! | the model's thought | a `thinking` block, in the answer only |
//! | the phase section | after the prompt, in `system` |
//! | the artifacts | a `text` block, the last of the last `user` message |
//! | a call required | `tool_choice: { "type": "any" }` |
//!
//! The messages must take turns, so the results of one answer share one
//! `user` message, and the person's next words join it.

use super::{Piece, Prompt, Wire, came_back, cut_off, grow, limit_key, list, missing, names, shown, text, used, values};
use crate::engine::card::Card;
use crate::engine::endpoint::Endpoint;
use crate::engine::run::{Answer, Call, KeyAs, Raw, Request, Step, Turn, Used};
use serde_json::{Value, json};

pub struct Messages;

impl Wire for Messages {
    fn name(&self) -> &'static str {
        "messages"
    }

    fn limit_keys(&self) -> &'static [&'static str] {
        &["max_tokens"]
    }

    fn request(&self, endpoint: &Endpoint, prompt: Prompt) -> Request {
        let mut messages = messages(self.name(), prompt.turns);
        if let Some(artifacts) = prompt.artifacts_told() {
            add_last(&mut messages, &artifacts);
        }
        let mut body = json!({
            "model": endpoint.model, "system": prompt.system(), "messages": messages,
            "stream": true,
        });
        body[limit_key(self, endpoint)] = json!(endpoint.limit);
        if !prompt.cards.is_empty() {
            let tools: Vec<Value> = prompt.cards.iter().map(tool).collect();
            body["tools"] = Value::Array(tools);
        }
        if prompt.requires_a_call() {
            body["tool_choice"] = json!({ "type": "any" });
        }
        let headers = vec![("anthropic-version".to_string(), "2023-06-01".to_string())];
        Request { path: "/messages".to_string(), headers, key: KeyAs::Header("x-api-key".to_string()), body }
    }

    fn answer(&self, body: &Value) -> Result<Answer, String> {
        let Some(blocks) = body["content"].as_array() else {
            return Err(missing(body, "content"));
        };
        if body["stop_reason"] == "max_tokens" {
            return Err(cut_off(self));
        }
        let mut words = String::new();
        let mut thought = String::new();
        let mut calls = Vec::new();
        for block in blocks {
            match block["type"].as_str().unwrap_or_default() {
                "text" => words.push_str(&text(&block["text"])),
                "thinking" => thought.push_str(&text(&block["thinking"])),
                "tool_use" => calls.push(call(block)),
                _ => {}
            }
        }
        let raw = Some(Raw { api: self.name().to_string(), blocks: Value::Array(blocks.clone()) });
        Ok(Answer { words: words.trim().to_string(), thought: thought.trim().to_string(), calls, raw, used: tokens(&body["usage"]) })
    }

    fn piece(&self, event: &Value) -> Option<Piece> {
        let delta = &event["delta"];
        match event["type"].as_str()? {
            "content_block_start" if event["content_block"]["type"] == "tool_use" => shown(Piece::Call, &event["content_block"]["name"]),
            "content_block_delta" if delta["type"] == "text_delta" => shown(Piece::Words, &delta["text"]),
            "content_block_delta" if delta["type"] == "thinking_delta" => shown(Piece::Thought, &delta["thinking"]),
            _ => None,
        }
    }

    /// The first event carries the message, still empty; each block is then
    /// started and grown; `message_delta` says why it ended and what it took.
    fn whole(&self, events: &[Value]) -> Option<Value> {
        let mut message = Value::Null;
        let mut blocks: Vec<Value> = Vec::new();
        let mut ended = false;
        for event in events {
            match event["type"].as_str().unwrap_or_default() {
                "message_start" => message = object(&event["message"]),
                "content_block_start" => blocks.push(object(&event["content_block"])),
                // (`last_mut`: blocks come one after another, so a change is
                // always to the newest.)
                "content_block_delta" => grow_block(blocks.last_mut()?, &event["delta"]),
                "message_delta" => {
                    message["stop_reason"] = event["delta"]["stop_reason"].clone();
                    message["usage"] = object(&message["usage"]);
                    for (name, count) in event["usage"].as_object().into_iter().flatten() {
                        message["usage"][name] = count.clone();
                    }
                }
                "message_stop" => ended = true,
                _ => {}
            }
        }
        // (`is_null`: no `message_start` ever came.)
        if !ended || message.is_null() {
            return None;
        }
        for block in &mut blocks {
            // A call's values grew as text; now that they are whole, they
            // are the JSON that text says.
            if block["type"] == "tool_use" {
                block["input"] = values(&block["input"]);
            }
        }
        message["content"] = Value::Array(blocks);
        Some(message)
    }
}

/// A JSON object from the server, to add to; an empty one when it sent
/// something else. (`value["name"] = ..` on a text or a list would stop the
/// program, where reading from one only gives `null`.)
fn object(given: &Value) -> Value {
    if given.is_object() { given.clone() } else { json!({}) }
}

/// Add what one `content_block_delta` brings to its block.
fn grow_block(block: &mut Value, delta: &Value) {
    match delta["type"].as_str().unwrap_or_default() {
        "text_delta" => grow(&mut block["text"], &delta["text"]),
        "thinking_delta" => grow(&mut block["thinking"], &delta["thinking"]),
        "signature_delta" => grow(&mut block["signature"], &delta["signature"]),
        // (A call starts with empty values, `{}`, which read as no text.)
        "input_json_delta" => grow(&mut block["input"], &delta["partial_json"]),
        _ => {}
    }
}

/// What an answer took. This API counts the part of the prompt it had kept
/// from before apart from the rest; all of it was read.
fn tokens(usage: &Value) -> Option<Used> {
    let mut took = used(&usage["input_tokens"], &usage["output_tokens"])?;
    for kept in ["cache_read_input_tokens", "cache_creation_input_tokens"] {
        took.read += usage[kept].as_u64().unwrap_or(0);
    }
    Some(took)
}

/// One tool's card, as this API lists it.
fn tool(card: &Card) -> Value {
    json!({ "name": names::sent(&card.name), "description": card.about, "input_schema": card.takes })
}

/// The run as messages that take turns. A person's words and a tool's
/// result are both the user's side, so they gather into one message until
/// the model answers again.
fn messages(api: &str, turns: &[Turn]) -> Vec<Value> {
    let mut messages: Vec<Value> = Vec::new();
    let mut users_side: Vec<Value> = Vec::new();
    for turn in turns {
        match turn {
            Turn::Person { words } => users_side.push(json!({ "type": "text", "text": words })),
            Turn::Notes(notes) => users_side.push(json!({ "type": "text", "text": notes.as_told() })),
            Turn::Tool(step) => users_side.push(result(step)),
            Turn::Model(answer) => {
                if !users_side.is_empty() {
                    // (`take`: hand over the gathered blocks, and leave an empty list in their place.)
                    messages.push(json!({ "role": "user", "content": std::mem::take(&mut users_side) }));
                }
                messages.push(json!({ "role": "assistant", "content": blocks(api, answer) }));
            }
        }
    }
    if !users_side.is_empty() {
        messages.push(json!({ "role": "user", "content": users_side }));
    }
    messages
}

/// Put the artifacts last: one more `text` block on the user's side, after
/// the person's words and the tools' results. The messages must take turns,
/// so they join the last `user` message; when the model spoke last, they
/// are a `user` message of their own.
fn add_last(messages: &mut Vec<Value>, artifacts: &str) {
    let block = json!({ "type": "text", "text": artifacts });
    match messages.last_mut().filter(|last| last["role"] == "user").and_then(|last| last["content"].as_array_mut()) {
        Some(blocks) => blocks.push(block),
        None => messages.push(json!({ "role": "user", "content": [block] })),
    }
}

/// One tool's result, as a block on the user's side.
fn result(step: &Step) -> Value {
    json!({ "type": "tool_result", "tool_use_id": step.call.id, "content": came_back(step), "is_error": step.failed })
}

/// What an answer is as an assistant message's blocks. When this API gave
/// the answer, its own blocks go back, since they hold the thinking with
/// its signature; only each call's id is set to the run's, because a
/// result is matched by the id it was stored under, which may be ours.
fn blocks(api: &str, answer: &Answer) -> Vec<Value> {
    // (`filter` on an `Option`: the kept answer, only when this API wrote it.)
    match answer.raw.as_ref().filter(|raw| raw.api == api) {
        Some(raw) => kept_blocks(raw, &answer.calls),
        None => plain_blocks(answer),
    }
}

/// The blocks the model gave, with the run's call ids. A text block
/// with nothing but spaces is left out: this API refuses one when it is sent
/// back.
fn kept_blocks(raw: &Raw, calls: &[Call]) -> Vec<Value> {
    // (`ids` hands out the run's call ids one at a time, in order: the
    // first `tool_use` block gets the first id, and so on.)
    let mut ids = calls.iter().map(|call| call.id.as_str());
    let mut blocks = Vec::new();
    for block in list(&raw.blocks) {
        if block["type"] == "text" && text(&block["text"]).trim().is_empty() {
            continue;
        }
        let mut block = block.clone();
        if block["type"] == "tool_use"
            && let Some(id) = ids.next()
        {
            block["id"] = json!(id);
        }
        // Values the model wrote as broken JSON are kept as its text; this
        // API takes only an object, so they go back as an empty one.
        if block["type"] == "tool_use" && !block["input"].is_object() {
            block["input"] = json!({});
        }
        blocks.push(block);
    }
    blocks
}

/// The blocks of an answer another API gave, from its plain parts.
fn plain_blocks(answer: &Answer) -> Vec<Value> {
    let mut blocks = Vec::new();
    if !answer.words.is_empty() {
        blocks.push(json!({ "type": "text", "text": answer.words }));
    }
    for call in &answer.calls {
        // (A call's values must be a JSON object here; anything else is sent as an empty one.)
        let input = if call.with.is_object() { call.with.clone() } else { json!({}) };
        blocks.push(json!({ "type": "tool_use", "id": call.id, "name": names::sent(&call.name), "input": input }));
    }
    blocks
}

/// One call the model asks for, as this API words it.
fn call(block: &Value) -> Call {
    Call { id: text(&block["id"]), name: names::heard(&text(&block["name"])), with: values(&block["input"]) }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    fn request_for(turns: &[Turn]) -> Request {
        let (endpoint, cards) = (fixture::endpoint("messages"), fixture::cards());
        Messages.request(&endpoint, Prompt::plain("Be brief.", &cards, turns))
    }

    fn call_of(id: &str) -> Call {
        Call { id: id.into(), name: "read".into(), with: json!({ "path": "a" }) }
    }

    fn step_of(id: &str, came_back: &str) -> Turn {
        Turn::Tool(Step { call: call_of(id), allowed: None, came_back: Some(came_back.into()), failed: false })
    }

    fn roles(request: &Request) -> Vec<&str> {
        request.body["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_run_becomes_messages_in_order() {
        let request = request_for(&fixture::turns());
        assert_eq!(request.path, "/messages");
        assert_eq!(request.key, KeyAs::Header("x-api-key".into()));
        assert_eq!(request.headers, [("anthropic-version".to_string(), "2023-06-01".to_string())]);
        assert_eq!(request.body["system"], "Be brief.");
        assert_eq!(roles(&request), ["user", "assistant", "user", "assistant"]);
        let messages = request.body["messages"].as_array().unwrap();
        assert_eq!(messages[0]["content"][0], json!({ "type": "text", "text": "What is in notes.txt?" }));
        assert_eq!(messages[1]["content"][0], json!({ "type": "text", "text": "I will look." }));
        assert_eq!(messages[1]["content"][1], json!({ "type": "tool_use", "id": "call-1", "name": "read", "input": { "path": "notes.txt" } }));
        assert_eq!(messages[2]["content"][0], json!({ "type": "tool_result", "tool_use_id": "call-1", "content": "hello", "is_error": false }));
        assert_eq!(request.body["tools"][0]["input_schema"]["required"], json!(["path"]));
        assert_eq!(request.body["max_tokens"], 256);
        assert_eq!(request.body["stream"], true);
    }

    #[test]
    fn no_tools_are_sent_when_the_engine_has_none() {
        let request = Messages.request(&fixture::endpoint("messages"), Prompt::plain("", &[], &[]));
        assert!(request.body.get("tools").is_none());
    }

    /// The shape recorded from the local model, 2026-12-15: thinking first,
    /// then the call, with no text block at all.
    #[test]
    fn an_answer_with_a_call_is_read() {
        let body = json!({ "type": "message", "role": "assistant", "stop_reason": "tool_use", "content": [
            { "type": "thinking", "thinking": "Read it.", "signature": "sig" },
            { "type": "tool_use", "id": "call_f8", "name": "read", "input": { "path": "notes.txt" } },
        ] });
        let answer = Messages.answer(&body).unwrap();
        assert_eq!(answer.words, "");
        assert_eq!(answer.thought, "Read it.");
        assert_eq!(answer.calls, [Call { id: "call_f8".into(), name: "read".into(), with: json!({ "path": "notes.txt" }) }]);
        assert_eq!(answer.raw.unwrap().api, "messages");
    }

    #[test]
    fn plain_words_are_read_and_trimmed() {
        let body = json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": " Hi " }, { "type": "text", "text": "there. " }] });
        let answer = Messages.answer(&body).unwrap();
        assert_eq!(answer.words, "Hi there.");
        assert!(answer.calls.is_empty());
    }

    #[test]
    fn a_cut_off_or_shapeless_reply_is_refused_with_the_reason() {
        let cut = json!({ "stop_reason": "max_tokens", "content": [{ "type": "text", "text": "Once" }] });
        assert!(Messages.answer(&cut).unwrap_err().contains("cut off"));
        assert!(Messages.answer(&json!({})).unwrap_err().contains("no `content`"));
        let error = json!({ "error": { "message": "model is busy" } });
        assert!(Messages.answer(&error).unwrap_err().contains("model is busy"));
    }

    #[test]
    fn results_of_two_calls_share_one_user_message_and_a_person_joins_it() {
        let two = Answer { calls: vec![call_of("a"), call_of("b")], ..Answer::default() };
        let turns = [
            Turn::Person { words: "Go.".into() },
            Turn::Model(two),
            step_of("a", "one"),
            step_of("b", "two"),
            Turn::Person { words: "Thanks.".into() },
        ];
        let request = request_for(&turns);
        assert_eq!(roles(&request), ["user", "assistant", "user"]);
        let last = request.body["messages"][2]["content"].as_array().unwrap();
        let kinds: Vec<&str> = last.iter().map(|block| block["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["tool_result", "tool_result", "text"]);
        assert_eq!(last[0]["tool_use_id"], "a");
        assert_eq!(last[1]["tool_use_id"], "b");
    }

    #[test]
    fn a_failed_step_is_sent_as_an_error() {
        let failed = Turn::Tool(Step { call: call_of("a"), allowed: None, came_back: Some("no such file".into()), failed: true });
        let request = request_for(&[Turn::Model(Answer { calls: vec![call_of("a")], ..Answer::default() }), failed]);
        assert_eq!(request.body["messages"][1]["content"][0]["is_error"], true);
    }

    fn kept_answer(api: &str) -> Answer {
        let kept = json!([
            { "type": "thinking", "thinking": "Hm.", "signature": "sig" },
            { "type": "tool_use", "id": "model-id", "name": "read", "input": { "path": "a" } },
        ]);
        Answer { calls: vec![call_of("ours-1")], raw: Some(Raw { api: api.into(), blocks: kept }), ..Answer::default() }
    }

    #[test]
    fn kept_blocks_go_back_with_the_runs_call_ids() {
        let request = request_for(&[Turn::Person { words: "Go.".into() }, Turn::Model(kept_answer("messages"))]);
        let sent = request.body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(sent[0]["signature"], "sig");
        assert_eq!(sent[1]["id"], "ours-1");
    }

    #[test]
    fn an_empty_kept_text_block_is_left_out() {
        let mut answer = kept_answer("messages");
        answer.raw = Some(Raw { api: "messages".into(), blocks: json!([{ "type": "text", "text": "" }, { "type": "text", "text": "\n\n" }, { "type": "tool_use", "id": "m", "name": "read", "input": {} }]) });
        let request = request_for(&[Turn::Person { words: "Go.".into() }, Turn::Model(answer)]);
        let sent = request.body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["type"], "tool_use");
    }

    #[test]
    fn a_run_begun_on_another_api_continues_here() {
        let request = request_for(&[Turn::Person { words: "Go.".into() }, Turn::Model(kept_answer("chat"))]);
        let sent = request.body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0], json!({ "type": "tool_use", "id": "ours-1", "name": "read", "input": { "path": "a" } }));
    }

    #[test]
    fn a_call_whose_values_are_not_an_object_is_sent_as_an_empty_one() {
        let odd = Call { id: "x".into(), name: "read".into(), with: json!("path=a") };
        let request = request_for(&[Turn::Model(Answer { calls: vec![odd], ..Answer::default() })]);
        assert_eq!(request.body["messages"][0]["content"][0]["input"], json!({}));
    }

    /// Pinned from the code as it was before phases and artifacts: with
    /// neither, the request is the same bytes.
    #[test]
    fn with_no_phase_and_no_artifact_the_request_is_exactly_as_before() {
        let (cards, turns) = (fixture::cards(), fixture::turns());
        let request = Messages.request(&fixture::endpoint("messages"), Prompt::plain("Be brief.", &cards, &turns));
        let before = r#"{"path":"/messages","headers":[["anthropic-version","2023-06-01"]],"key":{"header":"x-api-key"},"body":{"model":"small","system":"Be brief.","messages":[{"role":"user","content":[{"type":"text","text":"What is in notes.txt?"}]},{"role":"assistant","content":[{"type":"text","text":"I will look."},{"type":"tool_use","id":"call-1","name":"read","input":{"path":"notes.txt"}}]},{"role":"user","content":[{"type":"tool_result","tool_use_id":"call-1","content":"hello","is_error":false}]},{"role":"assistant","content":[{"type":"text","text":"It says hello."}]}],"stream":true,"max_tokens":256,"tools":[{"name":"read","description":"Reads a file.","input_schema":{"type":"object","properties":{"path":{"type":"string","description":"The file"}},"required":["path"]}}]}}"#;
        assert_eq!(serde_json::to_string(&request).unwrap(), before);
    }

    #[test]
    fn the_phase_section_follows_the_instructions() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Messages.request(&fixture::endpoint("messages"), fixture::full(&cards, &turns));
        assert_eq!(request.body["system"], "Be brief.\n\n## Phases\n\nNow, plan:\nRead first.");
    }

    #[test]
    fn a_call_only_phase_asks_for_a_tool_call_and_nothing_else() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Messages.request(&fixture::endpoint("messages"), fixture::full(&cards, &turns));
        assert_eq!(request.body["tool_choice"], json!({ "type": "any" }));
        let none = Messages.request(&fixture::endpoint("messages"), fixture::full(&[], &turns));
        assert!(none.body.get("tool_choice").is_none());
    }

    #[test]
    fn artifacts_come_after_the_newest_turn_and_the_sides_still_take_turns() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let told = json!({ "type": "text", "text": "Your artifacts now:\n\n### plan (7 characters)\n\n1. read" });
        // After a tool's result: in the same user message, after the result.
        let request = Messages.request(&fixture::endpoint("messages"), fixture::full(&cards, &turns));
        assert_eq!(roles(&request), ["user", "assistant", "user"]);
        let last = request.body["messages"][2]["content"].as_array().unwrap();
        assert_eq!((last.len(), &last[0]["type"], &last[1]), (2, &json!("tool_result"), &told));
        // After the model's own words: a user message of their own.
        let request = Messages.request(&fixture::endpoint("messages"), fixture::full(&cards, &fixture::turns()));
        assert_eq!(roles(&request), ["user", "assistant", "user", "assistant", "user"]);
        assert_eq!(request.body["messages"][4]["content"], json!([told]));
    }
}
