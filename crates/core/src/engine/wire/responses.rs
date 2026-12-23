//! The responses API: instructions beside a list of input items, each item
//! a message or a tool call or a tool's result.
//!
//! | plain part | here |
//! |---|---|
//! | the prompt | `instructions`, apart from the input |
//! | the person's words | an item with role `user` |
//! | the model's answer | an item with role `assistant`, then a `function_call` item per call |
//! | a tool's result | a `function_call_output` item carrying the call's id, starting with `Failed: ` when it failed |
//! | the model's thought | a `reasoning` item, in the answer only |
//! | the phase section | after the prompt, in `instructions` |
//! | the artifacts | an item with role `user`, last |
//! | a call required | `tool_choice: "required"` |

use super::{Piece, Prompt, Wire, came_back_marked, cut_off, limit_key, list, missing, names, shown, text, used, values};
use crate::engine::card::Card;
use crate::engine::endpoint::Endpoint;
use crate::engine::run::{Answer, Call, KeyAs, Raw, Request, Turn};
use serde_json::{Value, json};

pub struct Responses;

impl Wire for Responses {
    fn name(&self) -> &'static str {
        "responses"
    }

    fn limit_keys(&self) -> &'static [&'static str] {
        &["max_output_tokens"]
    }

    fn request(&self, endpoint: &Endpoint, prompt: Prompt) -> Request {
        let mut input: Vec<Value> = Vec::new();
        for turn in prompt.turns {
            input.extend(items(self.name(), turn));
        }
        if let Some(artifacts) = prompt.artifacts_told() {
            input.push(json!({ "role": "user", "content": artifacts }));
        }
        // (`store: false`: the server keeps nothing between steps, so every
        // step sends the whole run. `include` asks for the model's thinking
        // in a form it can be given back, since the server keeps none.)
        let mut body = json!({
            "model": endpoint.model, "instructions": prompt.system(), "input": input,
            "store": false, "stream": true,
            "include": ["reasoning.encrypted_content"],
        });
        body[limit_key(self, endpoint)] = json!(endpoint.limit);
        if !prompt.cards.is_empty() {
            let tools: Vec<Value> = prompt.cards.iter().map(tool).collect();
            body["tools"] = Value::Array(tools);
        }
        if prompt.requires_a_call() {
            body["tool_choice"] = json!("required");
        }
        Request { path: "/responses".to_string(), headers: Vec::new(), key: KeyAs::Bearer, body }
    }

    fn answer(&self, body: &Value) -> Result<Answer, String> {
        let Some(output) = body["output"].as_array() else {
            return Err(missing(body, "output"));
        };
        if body["status"] == "incomplete" {
            return Err(cut_off(self));
        }
        let mut words = String::new();
        let mut thought = String::new();
        let mut calls = Vec::new();
        for item in output {
            match item["type"].as_str().unwrap_or_default() {
                "message" => words.push_str(&texts(&item["content"])),
                "reasoning" => thought.push_str(&texts(&item["summary"])),
                "function_call" => calls.push(call(item)),
                _ => {}
            }
        }
        let raw = Some(Raw { api: self.name().to_string(), blocks: Value::Array(output.clone()) });
        Ok(Answer { words: words.trim().to_string(), thought: thought.trim().to_string(), calls, raw, used: used(&body["usage"]["input_tokens"], &body["usage"]["output_tokens"]) })
    }

    fn piece(&self, event: &Value) -> Option<Piece> {
        match event["type"].as_str()? {
            "response.output_text.delta" => shown(Piece::Words, &event["delta"]),
            "response.reasoning_summary_text.delta" => shown(Piece::Thought, &event["delta"]),
            "response.output_item.added" => shown(Piece::Call, &event["item"]["name"]),
            _ => None,
        }
    }

    /// This API's last event carries the whole answer, so nothing needs
    /// putting together.
    fn whole(&self, events: &[Value]) -> Option<Value> {
        // (`rev`: from the last event back.)
        for event in events.iter().rev() {
            if event["type"] == "response.completed" || event["type"] == "response.incomplete" {
                return Some(event["response"].clone());
            }
        }
        None
    }
}

/// One tool's card, as this API lists it.
fn tool(card: &Card) -> Value {
    json!({ "type": "function", "name": names::sent(&card.name), "description": card.about, "parameters": card.takes })
}

/// The input items one turn becomes: most turns are one, an answer is its
/// thought and words and then one per call.
fn items(api: &str, turn: &Turn) -> Vec<Value> {
    match turn {
        Turn::Person { words } => vec![json!({ "role": "user", "content": words })],
        Turn::Notes(notes) => vec![json!({ "role": "user", "content": notes.as_told() })],
        Turn::Tool(step) => vec![json!({ "type": "function_call_output", "call_id": step.call.id, "output": came_back_marked(step) })],
        Turn::Model(answer) => {
            let mut items = kept_thoughts(api, answer);
            if !answer.words.is_empty() {
                items.push(json!({ "role": "assistant", "content": answer.words }));
            }
            for call in &answer.calls {
                // This API carries a call's values as JSON text, not as JSON.
                items.push(json!({ "type": "function_call", "call_id": call.id, "name": names::sent(&call.name), "arguments": call.with.to_string() }));
            }
            items
        }
    }
}

/// The model's own thought items, sent back when this API gave them: one
/// that carries `encrypted_content` is how the model gets its earlier
/// thinking back. Words and calls are not taken from the kept items, only
/// from the plain parts: a call's id may have been replaced by ours, and a
/// kept call under the old id would not match its result. A kept item
/// loses its `id`, because the server does not store answers and so would
/// not know it.
fn kept_thoughts(api: &str, answer: &Answer) -> Vec<Value> {
    // (`filter` on an `Option`: the kept answer, only when this API wrote it.)
    let Some(raw) = answer.raw.as_ref().filter(|raw| raw.api == api) else {
        return Vec::new();
    };
    let mut thoughts = Vec::new();
    for item in list(&raw.blocks) {
        if item["type"] != "reasoning" || item["encrypted_content"].is_null() {
            continue;
        }
        let mut item = item.clone();
        if let Some(fields) = item.as_object_mut() {
            fields.remove("id");
        }
        thoughts.push(item);
    }
    thoughts
}

/// The text of each part of a list, joined: `[{"text": "a"}, {"text": "b"}]` is `ab`.
fn texts(parts: &Value) -> String {
    let mut joined = String::new();
    for part in list(parts) {
        joined.push_str(&text(&part["text"]));
    }
    joined
}

/// One call the model asks for, as this API words it.
fn call(item: &Value) -> Call {
    Call { id: text(&item["call_id"]), name: names::heard(&text(&item["name"])), with: values(&item["arguments"]) }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;
    use crate::engine::run::Step;

    fn request_for(turns: &[Turn]) -> Request {
        let (endpoint, cards) = (fixture::endpoint("responses"), fixture::cards());
        Responses.request(&endpoint, Prompt::plain("Be brief.", &cards, turns))
    }

    #[test]
    fn a_run_becomes_input_items_in_order() {
        let request = request_for(&fixture::turns());
        assert_eq!(request.path, "/responses");
        assert_eq!(request.key, KeyAs::Bearer);
        assert_eq!(request.body["instructions"], "Be brief.");
        let input = request.body["input"].as_array().unwrap();
        let kinds: Vec<String> = input.iter().map(|item| item["type"].as_str().or(item["role"].as_str()).unwrap().to_string()).collect();
        assert_eq!(kinds, ["user", "assistant", "function_call", "function_call_output", "assistant"]);
        assert_eq!(input[2]["arguments"], "{\"path\":\"notes.txt\"}");
        assert_eq!(input[3]["call_id"], "call-1");
        assert_eq!(input[3]["output"], "hello");
        assert_eq!(request.body["tools"][0], json!({
            "type": "function", "name": "read", "description": "Reads a file.", "parameters": fixture::cards()[0].takes,
        }));
        assert_eq!(request.body["max_output_tokens"], 256);
        assert_eq!(request.body["store"], false);
        assert_eq!(request.body["stream"], true);
        assert_eq!(request.body["include"], json!(["reasoning.encrypted_content"]));
    }

    #[test]
    fn no_tools_are_sent_when_the_engine_has_none() {
        let request = Responses.request(&fixture::endpoint("responses"), Prompt::plain("", &[], &[]));
        assert!(request.body.get("tools").is_none());
    }

    /// The shape recorded from the local model, 2026-12-15: an empty message
    /// comes between the thought and the call.
    #[test]
    fn an_answer_with_a_call_is_read() {
        let body = json!({ "status": "completed", "output": [
            { "type": "reasoning", "id": "rs_1", "summary": [{ "type": "summary_text", "text": "I can read the file." }] },
            { "type": "message", "id": "msg_1", "role": "assistant", "content": [{ "type": "output_text", "text": "", "annotations": [] }] },
            { "type": "function_call", "id": "fc_1", "call_id": "call_aa", "name": "read", "arguments": "{\"path\": \"notes.txt\"}" },
        ] });
        let answer = Responses.answer(&body).unwrap();
        assert_eq!(answer.words, "");
        assert_eq!(answer.thought, "I can read the file.");
        assert_eq!(answer.calls, [Call { id: "call_aa".into(), name: "read".into(), with: json!({ "path": "notes.txt" }) }]);
        let raw = answer.raw.unwrap();
        assert_eq!(raw.api, "responses");
        assert_eq!(raw.blocks.as_array().unwrap().len(), 3);
    }

    #[test]
    fn plain_words_are_read_and_trimmed() {
        let body = json!({ "status": "completed", "output": [
            { "type": "message", "content": [{ "type": "output_text", "text": " Hi" }, { "type": "output_text", "text": " there. " }] },
        ] });
        let answer = Responses.answer(&body).unwrap();
        assert_eq!(answer.words, "Hi there.");
        assert!(answer.calls.is_empty());
    }

    #[test]
    fn a_cut_off_or_shapeless_reply_is_refused_with_the_reason() {
        let cut = json!({ "status": "incomplete", "output": [] });
        assert!(Responses.answer(&cut).unwrap_err().contains("cut off"));
        assert!(Responses.answer(&json!({})).unwrap_err().contains("no `output`"));
        let error = json!({ "error": { "message": "model is busy" } });
        assert!(Responses.answer(&error).unwrap_err().contains("model is busy"));
    }

    #[test]
    fn a_failed_step_is_sent_as_an_error() {
        let call = Call { id: "a".into(), name: "read".into(), with: json!({ "path": "a" }) };
        let failed = Turn::Tool(Step { call: call.clone(), allowed: None, came_back: Some("no such file".into()), failed: true });
        let request = request_for(&[Turn::Model(Answer { calls: vec![call], ..Answer::default() }), failed]);
        assert_eq!(request.body["input"][1]["output"], "Failed: no such file");
    }

    fn kept_answer(api: &str) -> Answer {
        let kept = json!([
            { "type": "reasoning", "id": "rs_1", "encrypted_content": "abc", "summary": [] },
            { "type": "reasoning", "id": "rs_2", "summary": [{ "type": "summary_text", "text": "no secret" }] },
            { "type": "function_call", "id": "fc_1", "call_id": "model-id", "name": "read", "arguments": "{}" },
        ]);
        let call = Call { id: "ours-1".into(), name: "read".into(), with: json!({ "path": "a" }) };
        Answer { words: String::new(), thought: String::new(), calls: vec![call], raw: Some(Raw { api: api.into(), blocks: kept }), used: None }
    }

    #[test]
    fn kept_thoughts_go_back_without_ids_and_calls_follow_the_runs_ids() {
        let request = request_for(&[Turn::Person { words: "Go.".into() }, Turn::Model(kept_answer("responses"))]);
        let input = request.body["input"].as_array().unwrap();
        assert_eq!(input.len(), 3);
        assert_eq!(input[1], json!({ "type": "reasoning", "encrypted_content": "abc", "summary": [] }));
        assert_eq!(input[2]["type"], "function_call");
        assert_eq!(input[2]["call_id"], "ours-1");
    }

    #[test]
    fn a_run_begun_on_another_api_continues_here() {
        let request = request_for(&[Turn::Person { words: "Go.".into() }, Turn::Model(kept_answer("chat"))]);
        let input = request.body["input"].as_array().unwrap();
        assert_eq!(input.len(), 2);
        assert_eq!(input[1]["call_id"], "ours-1");
        let plain = request_for(&fixture::turns());
        assert_eq!(plain.body["input"].as_array().unwrap().len(), 5);
    }

    /// Pinned from the code as it was before phases and artifacts: with
    /// neither, the request is the same bytes.
    #[test]
    fn with_no_phase_and_no_artifact_the_request_is_exactly_as_before() {
        let (cards, turns) = (fixture::cards(), fixture::turns());
        let request = Responses.request(&fixture::endpoint("responses"), Prompt::plain("Be brief.", &cards, &turns));
        let before = r#"{"path":"/responses","headers":[],"key":"bearer","body":{"model":"small","instructions":"Be brief.","input":[{"role":"user","content":"What is in notes.txt?"},{"role":"assistant","content":"I will look."},{"type":"function_call","call_id":"call-1","name":"read","arguments":"{\"path\":\"notes.txt\"}"},{"type":"function_call_output","call_id":"call-1","output":"hello"},{"role":"assistant","content":"It says hello."}],"store":false,"stream":true,"include":["reasoning.encrypted_content"],"max_output_tokens":256,"tools":[{"type":"function","name":"read","description":"Reads a file.","parameters":{"type":"object","properties":{"path":{"type":"string","description":"The file"}},"required":["path"]}}]}}"#;
        assert_eq!(serde_json::to_string(&request).unwrap(), before);
    }

    #[test]
    fn the_phase_section_follows_the_instructions() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Responses.request(&fixture::endpoint("responses"), fixture::full(&cards, &turns));
        assert_eq!(request.body["instructions"], "Be brief.\n\n## Phases\n\nNow, plan:\nRead first.");
    }

    #[test]
    fn a_call_only_phase_asks_for_a_tool_call_and_nothing_else() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Responses.request(&fixture::endpoint("responses"), fixture::full(&cards, &turns));
        assert_eq!(request.body["tool_choice"], "required");
        let none = Responses.request(&fixture::endpoint("responses"), fixture::full(&[], &turns));
        assert!(none.body.get("tool_choice").is_none());
    }

    #[test]
    fn artifacts_come_after_the_newest_turn() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Responses.request(&fixture::endpoint("responses"), fixture::full(&cards, &turns));
        let input = request.body["input"].as_array().unwrap();
        assert_eq!(input.len(), 5);
        assert_eq!(input[3]["type"], "function_call_output");
        assert_eq!(input[4], json!({ "role": "user", "content": "Your artifacts now:\n\n### plan (7 characters)\n\n1. read" }));
    }
}
