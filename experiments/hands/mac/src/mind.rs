//! mind.rs: the model that says what to do next: any server that speaks the chat completions API.

use std::time::Duration;

use hands::Soon;
use serde_json::{Value, json};

pub const SERVER: &str = "http://127.0.0.1:8873/v1";
pub const MODEL: &str = "Muse-Glimmer-1.5-30B-oQ4e-q4q8";

/// One question and its picture, answered. `reasoning` is `low`, `medium`…, or `none`.
pub fn ask(words: &str, picture: Option<&str>, reasoning: &str) -> Result<String, String> {
    let content = match picture {
        Some(address) => json!([{"type": "text", "text": words}, {"type": "image_url", "image_url": {"url": address}}]),
        None => json!(words),
    };
    let mut body = json!({"model": MODEL, "messages": [{"role": "user", "content": content}], "temperature": 0, "max_tokens": 1500});
    match reasoning {
        "none" => body["chat_template_kwargs"] = json!({"enable_thinking": false}),
        effort => body["reasoning_effort"] = json!(effort),
    }
    // No limit on the model's own time but this: a server that is gone must not hold the hands on.
    let agent = ureq::Agent::new_with_config(ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(300))).build());
    let mut came = agent
        .post(format!("{SERVER}/chat/completions"))
        .content_type("application/json")
        .send(body.to_string())
        .map_err(|problem| format!("the model did not answer: {problem}"))?;
    let text = came.body_mut().read_to_string().map_err(|problem| format!("the answer broke off: {problem}"))?;
    let answer: Value = serde_json::from_str(&text).map_err(|problem| format!("the answer is no JSON: {problem}"))?;
    answer["choices"][0]["message"]["content"].as_str().map(str::to_string).ok_or(format!("the answer holds no words: {text}"))
}

/// The same as the loop takes it.
pub fn mind(reasoning: &'static str) -> impl FnMut(String, Option<String>) -> Soon<'static, Result<String, String>> {
    move |words, picture| Box::pin(async move { ask(&words, picture.as_deref(), reasoning) })
}
