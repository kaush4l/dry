//! The chat completions API: a list of messages, each with a role.
//!
//! | plain part | here |
//! |---|---|
//! | the prompt | a `system` message, first |
//! | the person's words | a `user` message |
//! | the model's answer | an `assistant` message, its calls in `tool_calls` |
//! | a tool's result | a `tool` message carrying the call's id, starting with `Failed: ` when it failed |
//! | the model's thought | `reasoning_content`, in the answer only |
//! | the phase section | after the prompt, in the same `system` message |
//! | the artifacts | at the end of the last message when the user wrote it, else a `user` message of their own, last |
//! | a call required | `tool_choice: "required"` |
//!
//! This API needs nothing of its own back, so an answer keeps no raw blocks.

use super::{Piece, Prompt, Wire, came_back_marked, cut_off, grow, limit_key, list, missing, names, shown, text, used, values};
use crate::engine::card::Card;
use crate::engine::endpoint::Endpoint;
use crate::engine::run::{Answer, Call, KeyAs, Request, Turn};
use serde_json::{Value, json};

pub struct Chat;

impl Wire for Chat {
    fn name(&self) -> &'static str {
        "chat"
    }

    fn limit_keys(&self) -> &'static [&'static str] {
        &["max_tokens", "max_completion_tokens"]
    }

    fn request(&self, endpoint: &Endpoint, prompt: Prompt) -> Request {
        let mut messages = vec![json!({ "role": "system", "content": prompt.system() })];
        for turn in prompt.turns {
            messages.push(message(turn));
        }
        if let Some(artifacts) = prompt.artifacts_told() {
            add_last(&mut messages, &artifacts);
        }
        let mut body = json!({ "model": endpoint.model, "messages": messages, "stream": true });
        body[limit_key(self, endpoint)] = json!(endpoint.limit);
        // A streamed answer says how many tokens it took only when asked to.
        body["stream_options"] = json!({ "include_usage": true });
        if !prompt.cards.is_empty() {
            let tools: Vec<Value> = prompt.cards.iter().map(tool).collect();
            body["tools"] = Value::Array(tools);
        }
        if prompt.requires_a_call() {
            body["tool_choice"] = json!("required");
        }
        Request { path: "/chat/completions".to_string(), headers: Vec::new(), key: KeyAs::Bearer, body }
    }

    fn answer(&self, body: &Value) -> Result<Answer, String> {
        let Some(choice) = body.pointer("/choices/0") else {
            return Err(missing(body, "choices"));
        };
        if choice["finish_reason"] == "length" {
            return Err(cut_off(self));
        }
        let message = &choice["message"];
        let calls: Vec<Call> = list(&message["tool_calls"]).iter().map(call).collect();
        let words = text(&message["content"]);
        let thought = text(&message["reasoning_content"]);
        Ok(Answer { words: words.trim().to_string(), thought: thought.trim().to_string(), calls, raw: None, used: used(&body["usage"]["prompt_tokens"], &body["usage"]["completion_tokens"]) })
    }

    fn piece(&self, event: &Value) -> Option<Piece> {
        let delta = event.pointer("/choices/0/delta")?;
        // (`or_else`: when the first gives nothing to show, try the next.)
        shown(Piece::Words, &delta["content"])
            .or_else(|| shown(Piece::Thought, &delta["reasoning_content"]))
            .or_else(|| shown(Piece::Call, &delta["tool_calls"][0]["function"]["name"]))
    }

    /// Every event adds to the one message: text to its text, and a part of
    /// a call to that call. The event with a `finish_reason` is the end.
    fn whole(&self, events: &[Value]) -> Option<Value> {
        let mut message = json!({ "role": "assistant", "content": "", "reasoning_content": "" });
        let mut calls: Vec<Value> = Vec::new();
        let mut finish = Value::Null;
        let mut usage = Value::Null;
        for event in events {
            if event["usage"].is_object() {
                usage = event["usage"].clone();
            }
            let Some(choice) = event.pointer("/choices/0") else { continue };
            let delta = &choice["delta"];
            grow(&mut message["content"], &delta["content"]);
            grow(&mut message["reasoning_content"], &delta["reasoning_content"]);
            for part in list(&delta["tool_calls"]) {
                add_call_part(&mut calls, part);
            }
            if choice["finish_reason"].is_string() {
                finish = choice["finish_reason"].clone();
            }
        }
        if finish.is_null() {
            return None;
        }
        message["tool_calls"] = Value::Array(calls);
        Some(json!({ "choices": [{ "finish_reason": finish, "message": message }], "usage": usage }))
    }
}

/// Add one part of a call to the calls so far. `index` says which call it
/// belongs to: only a name for it, as some servers count from one. A server
/// that leaves it out starts a new call with each id.
fn add_call_part(calls: &mut Vec<Value>, part: &Value) {
    let names_one = !text(&part["id"]).is_empty();
    let at = match part["index"].as_u64() {
        // (`position`: the place of the first call with this index, if any;
        // `unwrap_or`: else the place after the last, for a new one.)
        Some(index) => calls.iter().position(|call| call["index"] == index).unwrap_or(calls.len()),
        None if names_one || calls.is_empty() => calls.len(),
        None => calls.len() - 1,
    };
    if at == calls.len() {
        calls.push(json!({ "index": part["index"], "id": "", "type": "function", "function": { "name": "", "arguments": "" } }));
    }
    let call = &mut calls[at];
    if names_one {
        call["id"] = part["id"].clone();
    }
    let function = &part["function"];
    grow(&mut call["function"]["name"], &function["name"]);
    // Some servers send the values as JSON at once, not as growing text.
    if function["arguments"].is_object() {
        call["function"]["arguments"] = function["arguments"].clone();
    } else {
        grow(&mut call["function"]["arguments"], &function["arguments"]);
    }
}

/// Put the artifacts last: at the end of the newest message when the user
/// wrote it (the person's words, or notes), else in a `user` message of
/// their own. The run is not changed: the next request is built from the
/// run again, and carries the artifacts as they are then.
fn add_last(messages: &mut Vec<Value>, artifacts: &str) {
    match messages.last_mut() {
        Some(last) if last["role"] == "user" => last["content"] = json!(format!("{}\n\n{artifacts}", text(&last["content"]))),
        _ => messages.push(json!({ "role": "user", "content": artifacts })),
    }
}

/// One tool's card, as this API lists it.
fn tool(card: &Card) -> Value {
    json!({ "type": "function", "function": { "name": names::sent(&card.name), "description": card.about, "parameters": card.takes } })
}

/// One turn as this API's message.
fn message(turn: &Turn) -> Value {
    match turn {
        Turn::Person { words } => json!({ "role": "user", "content": words }),
        Turn::Notes(notes) => json!({ "role": "user", "content": notes.as_told() }),
        Turn::Tool(step) => json!({ "role": "tool", "tool_call_id": step.call.id, "content": came_back_marked(step) }),
        Turn::Model(answer) => {
            let mut message = json!({ "role": "assistant", "content": answer.words });
            if !answer.calls.is_empty() {
                // This API carries a call's values as JSON text, not as JSON.
                let calls: Vec<Value> = answer
                    .calls
                    .iter()
                    .map(|call| json!({ "id": call.id, "type": "function", "function": { "name": names::sent(&call.name), "arguments": call.with.to_string() } }))
                    .collect();
                message["tool_calls"] = Value::Array(calls);
            }
            message
        }
    }
}

/// One call the model asks for, as this API words it.
fn call(item: &Value) -> Call {
    Call { id: text(&item["id"]), name: names::heard(&text(&item["function"]["name"])), with: values(&item["function"]["arguments"]) }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;
    use crate::engine::run::{Raw, Step};

    fn request_for(turns: &[Turn]) -> Request {
        let (endpoint, cards) = (fixture::endpoint("chat"), fixture::cards());
        Chat.request(&endpoint, Prompt::plain("Be brief.", &cards, turns))
    }

    fn roles(request: &Request) -> Vec<&str> {
        request.body["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_run_becomes_messages_in_order() {
        let request = request_for(&fixture::turns());
        assert_eq!(request.path, "/chat/completions");
        assert_eq!(request.key, KeyAs::Bearer);
        assert_eq!(roles(&request), ["system", "user", "assistant", "tool", "assistant"]);
        let messages = request.body["messages"].as_array().unwrap();
        assert_eq!(messages[0]["content"], "Be brief.");
        assert_eq!(messages[2]["tool_calls"][0]["function"]["arguments"], "{\"path\":\"notes.txt\"}");
        assert_eq!(messages[3]["tool_call_id"], "call-1");
        assert_eq!(messages[3]["content"], "hello");
        assert_eq!(request.body["tools"][0]["function"]["parameters"]["required"], json!(["path"]));
        assert_eq!(request.body["model"], "small");
        assert_eq!(request.body["max_tokens"], 256);
    }

    #[test]
    fn no_tools_are_sent_when_the_engine_has_none() {
        let request = Chat.request(&fixture::endpoint("chat"), Prompt::plain("", &[], &[]));
        assert!(request.body.get("tools").is_none());
    }

    /// The shape recorded from the local model, 2026-12-15: the words may
    /// be absent, and the thought comes beside them.
    #[test]
    fn an_answer_with_a_call_is_read() {
        let body = json!({ "choices": [{ "finish_reason": "tool_calls", "message": {
            "role": "assistant", "reasoning_content": "I should read it.",
            "tool_calls": [{ "id": "call_9", "type": "function", "function": { "name": "read", "arguments": "{\"path\": \"notes.txt\"}" } }]
        } }] });
        let answer = Chat.answer(&body).unwrap();
        assert_eq!(answer.words, "");
        assert_eq!(answer.thought, "I should read it.");
        assert_eq!(answer.calls, [Call { id: "call_9".into(), name: "read".into(), with: json!({ "path": "notes.txt" }) }]);
        assert_eq!(answer.raw, None);
    }

    /// Some servers send a call's values as JSON, not as JSON text.
    #[test]
    fn a_call_whose_values_come_as_json_is_read() {
        let body = json!({ "choices": [{ "finish_reason": "tool_calls", "message": {
            "tool_calls": [{ "id": "c", "type": "function", "function": { "name": "read", "arguments": { "path": "notes.txt" } } }]
        } }] });
        assert_eq!(Chat.answer(&body).unwrap().calls[0].with, json!({ "path": "notes.txt" }));
    }

    /// Two calls whose parts come mixed, the values in three parts.
    #[test]
    fn a_streamed_answer_with_two_calls_is_put_together() {
        let part = |index: u64, id: &str, name: &str, arguments: &str| {
            json!({ "choices": [{ "delta": { "tool_calls": [{ "index": index, "id": id, "function": { "name": name, "arguments": arguments } }] } }] })
        };
        let events = [
            part(0, "a", "read", "{\"pa"),
            part(1, "b", "read", "{\"path\":\"two\"}"),
            part(0, "", "", "th\":\"one\"}"),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
        ];
        let answer = Chat.answer(&Chat.whole(&events).unwrap()).unwrap();
        let read: Vec<(&str, &Value)> = answer.calls.iter().map(|call| (call.id.as_str(), &call.with["path"])).collect();
        assert_eq!(read, [("a", &json!("one")), ("b", &json!("two"))]);
        assert_eq!(answer.used, None);
    }

    /// Some servers count the calls from one, or skip a number.
    #[test]
    fn a_call_whose_index_does_not_start_at_zero_stays_one_call() {
        let part = |index: u64, id: &str, name: &str, arguments: &str| {
            json!({ "choices": [{ "delta": { "tool_calls": [{ "index": index, "id": id, "function": { "name": name, "arguments": arguments } }] } }] })
        };
        let events = [
            part(1, "a", "read", "{\"path\":"),
            part(1, "", "", "\"one\"}"),
            part(900, "b", "read", "{\"path\":"),
            part(900, "", "", "\"two\"}"),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
        ];
        let answer = Chat.answer(&Chat.whole(&events).unwrap()).unwrap();
        let read: Vec<(&str, &Value)> = answer.calls.iter().map(|call| (call.id.as_str(), &call.with["path"])).collect();
        assert_eq!(read, [("a", &json!("one")), ("b", &json!("two"))]);
    }

    #[test]
    fn calls_streamed_without_an_index_are_told_apart_by_their_ids() {
        let part = |function: Value, id: Value| json!({ "choices": [{ "delta": { "tool_calls": [{ "id": id, "function": function }] } }] });
        let events = [
            part(json!({ "name": "read", "arguments": { "path": "one" } }), json!("a")),
            part(json!({ "name": "read", "arguments": "{\"path\":" }), json!("b")),
            part(json!({ "arguments": "\"two\"}" }), Value::Null),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
        ];
        let answer = Chat.answer(&Chat.whole(&events).unwrap()).unwrap();
        let read: Vec<&Value> = answer.calls.iter().map(|call| &call.with["path"]).collect();
        assert_eq!(read, [&json!("one"), &json!("two")]);
    }

    #[test]
    fn plain_words_are_read_and_trimmed() {
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "role": "assistant", "content": " Hi." } }] });
        let answer = Chat.answer(&body).unwrap();
        assert_eq!(answer.words, "Hi.");
        assert!(answer.calls.is_empty());
    }

    #[test]
    fn a_cut_off_or_shapeless_reply_is_refused_with_the_reason() {
        let cut = json!({ "choices": [{ "finish_reason": "length", "message": { "content": "Once upon" } }] });
        assert!(Chat.answer(&cut).unwrap_err().contains("cut off"));
        assert!(Chat.answer(&json!({})).unwrap_err().contains("no `choices`"));
        let error = json!({ "error": { "message": "model is busy" } });
        assert!(Chat.answer(&error).unwrap_err().contains("model is busy"));
    }

    #[test]
    fn a_failed_step_is_sent_as_an_error() {
        let call = Call { id: "a".into(), name: "read".into(), with: json!({ "path": "a" }) };
        let failed = Turn::Tool(Step { call: call.clone(), allowed: None, came_back: Some("no such file".into()), failed: true });
        let request = request_for(&[Turn::Model(Answer { calls: vec![call], ..Answer::default() }), failed]);
        assert_eq!(request.body["messages"][2]["content"], "Failed: no such file");
    }

    #[test]
    fn a_run_begun_on_another_api_continues_here() {
        let call = Call { id: "ours-1".into(), name: "read".into(), with: json!({ "path": "a" }) };
        let kept = json!([{ "type": "thinking", "thinking": "Hm.", "signature": "sig" }]);
        let answer = Answer { calls: vec![call], raw: Some(Raw { api: "messages".into(), blocks: kept }), ..Answer::default() };
        let request = request_for(&[Turn::Person { words: "Go.".into() }, Turn::Model(answer)]);
        let sent = &request.body["messages"][2];
        assert_eq!(sent["tool_calls"][0]["id"], "ours-1");
        assert!(sent.get("thinking").is_none());
    }

    /// Pinned from the code as it was before phases and artifacts: with
    /// neither, the request is the same bytes.
    #[test]
    fn with_no_phase_and_no_artifact_the_request_is_exactly_as_before() {
        let (cards, turns) = (fixture::cards(), fixture::turns());
        let request = Chat.request(&fixture::endpoint("chat"), Prompt::plain("Be brief.", &cards, &turns));
        let before = r#"{"path":"/chat/completions","headers":[],"key":"bearer","body":{"model":"small","messages":[{"role":"system","content":"Be brief."},{"role":"user","content":"What is in notes.txt?"},{"role":"assistant","content":"I will look.","tool_calls":[{"id":"call-1","type":"function","function":{"name":"read","arguments":"{\"path\":\"notes.txt\"}"}}]},{"role":"tool","tool_call_id":"call-1","content":"hello"},{"role":"assistant","content":"It says hello."}],"stream":true,"max_tokens":256,"stream_options":{"include_usage":true},"tools":[{"type":"function","function":{"name":"read","description":"Reads a file.","parameters":{"type":"object","properties":{"path":{"type":"string","description":"The file"}},"required":["path"]}}}]}}"#;
        assert_eq!(serde_json::to_string(&request).unwrap(), before);
    }

    #[test]
    fn the_phase_section_follows_the_instructions_in_the_system_message() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Chat.request(&fixture::endpoint("chat"), fixture::full(&cards, &turns));
        assert_eq!(request.body["messages"][0], json!({ "role": "system", "content": "Be brief.\n\n## Phases\n\nNow, plan:\nRead first." }));
    }

    #[test]
    fn a_call_only_phase_asks_for_a_tool_call_and_nothing_else() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Chat.request(&fixture::endpoint("chat"), fixture::full(&cards, &turns));
        assert_eq!(request.body["tool_choice"], "required");
        // With no tool to call, none can be required.
        let none = Chat.request(&fixture::endpoint("chat"), fixture::full(&[], &turns));
        assert!(none.body.get("tool_choice").is_none());
    }

    #[test]
    fn artifacts_come_after_the_newest_turn() {
        let (cards, mut turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let told = "Your artifacts now:\n\n### plan (7 characters)\n\n1. read";
        // After a tool's result: a message of their own, in the user's role.
        let request = Chat.request(&fixture::endpoint("chat"), fixture::full(&cards, &turns));
        assert_eq!(roles(&request), ["system", "user", "assistant", "tool", "user"]);
        assert_eq!(request.body["messages"][4]["content"], told);
        assert_eq!(request.body["messages"][3]["content"], "hello", "the result before them is as it was");
        // After the person's words: at the end of that message.
        turns.push(Turn::Person { words: "And now?".into() });
        let request = Chat.request(&fixture::endpoint("chat"), fixture::full(&cards, &turns));
        assert_eq!(roles(&request), ["system", "user", "assistant", "tool", "user"]);
        assert_eq!(request.body["messages"][4]["content"], format!("And now?\n\n{told}"));
        assert_eq!(request.body["messages"][1]["content"], "What is in notes.txt?", "older words carry none");
    }
}
