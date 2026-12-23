//! hands-browser: the same loop in a page, on the page's own preview.
//!
//! A browser keeps every page to itself: a page cannot see or press anything outside its own document,
//! with any permission. What it can do is work in what it shows: the preview it holds in a frame of its
//! own. Events made here are the page's, not the person's (`isTrusted` is false), so a preview that asks
//! for a true press (a file picker, full screen) refuses them.

mod body;

use std::rc::Rc;

pub use body::Preview;
use hands::{App, End, Rules, Session, Sight, Soon, StartedBy, run};
use js_sys::Promise;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{HtmlElement, HtmlIFrameElement, HtmlInputElement, KeyboardEvent, RequestInit, Response};

const MODEL: &str = "Muse-Glimmer-1.5-30B-oQ4e-q4q8";
const SERVER: &str = "http://127.0.0.1:8873/v1/chat/completions";

/// The name the page's own preview goes by in the rules.
pub const PREVIEW: &str = "dev.dry.preview";
/// A page has no process numbers; this one stands for the preview.
pub const OWN: i32 = 1;

/// A session that reaches the preview and nothing else.
pub fn session() -> Session {
    Session::new(Rules { apps: vec![PREVIEW.into()] }, StartedBy::ItsOwnWindow { pid: OWN })
}

pub fn app(title: String) -> App {
    App { pid: OWN, name: "the preview".into(), bundle: PREVIEW.into(), title }
}

/// Sets the page up, when it is the experiment's own (a test has none of its parts).
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let document = web_sys::window().and_then(|window| window.document()).ok_or("no page")?;
    let Some(button) = document.get_element_by_id("start") else { return Ok(()) };
    let part = |name: &str| document.get_element_by_id(name).ok_or(JsValue::from(format!("the page has no {name}")));
    let frame: HtmlIFrameElement = part("preview")?.dyn_into()?;
    let goal: HtmlInputElement = part("goal")?.dyn_into()?;
    let said: HtmlElement = part("said")?.dyn_into()?;
    let button: HtmlElement = button.dyn_into()?;
    let parts = Rc::new((frame, goal, said, button.clone(), document.clone()));
    let press = Closure::<dyn FnMut()>::new(move || {
        let parts = parts.clone();
        spawn_local(async move {
            let (frame, goal, said, button, document) = &*parts;
            // One press, one session.
            let _ = button.set_attribute("disabled", "");
            let _ = frame.set_attribute("class", "on");
            said.set_text_content(Some("on: Escape stops it"));
            let mut session = session();
            let stop = session.stop.clone();
            let escape = Closure::<dyn FnMut(KeyboardEvent)>::new(move |event: KeyboardEvent| {
                if event.is_trusted() && event.key() == "Escape" {
                    stop.now();
                }
            });
            let listens = escape.as_ref().unchecked_ref();
            // The key goes to whichever document has the cursor: the page's or the preview's.
            let documents = [Some(document.clone()), frame.content_document()];
            for document in documents.iter().flatten() {
                let _ = document.add_event_listener_with_callback("keydown", listens);
            }
            let end = run(&mut Preview(frame.clone()), &mut mind, &goal.value(), Sight::Elements, &mut session).await;
            for document in documents.iter().flatten() {
                let _ = document.remove_event_listener_with_callback("keydown", listens);
            }
            let words = match end {
                End::Said(words) => format!("It says: {words}"),
                End::Stopped => "You stopped it.".into(),
                End::Stuck(on) => format!("It got no further than {on}"),
                End::Failed(why) => why,
            };
            let log: Vec<String> = session.log.iter().map(|line| format!("{}. {} → {}", line.number, line.asked, line.came)).collect();
            said.set_text_content(Some(&format!("{words}\n{}", log.join("\n"))));
            let _ = frame.remove_attribute("class");
            let _ = button.remove_attribute("disabled");
        });
    });
    button.add_event_listener_with_callback("click", press.as_ref().unchecked_ref())?;
    // The button's work, for as long as the page is open.
    press.forget();
    Ok(())
}

fn mind(words: String, _picture: Option<String>) -> Soon<'static, Result<String, String>> {
    Box::pin(async move {
        let body = serde_json::json!({"model": MODEL, "messages": [{"role": "user", "content": words}], "temperature": 0, "max_tokens": 1500, "reasoning_effort": "low"});
        let options = RequestInit::new();
        options.set_method("POST");
        options.set_body(&body.to_string().into());
        let said = |problem: JsValue| format!("the model did not answer: {problem:?}");
        let window = web_sys::window().ok_or("no page")?;
        let headers = web_sys::Headers::new().map_err(said)?;
        headers.set("content-type", "application/json").map_err(said)?;
        options.set_headers(&headers);
        let came: Response = JsFuture::from(window.fetch_with_str_and_init(SERVER, &options)).await.map_err(said)?.unchecked_into();
        let text = JsFuture::from(came.text().map_err(said)?).await.map_err(said)?.as_string().unwrap_or_default();
        let answer: serde_json::Value = serde_json::from_str(&text).map_err(|problem| format!("the answer is no JSON: {problem}"))?;
        answer["choices"][0]["message"]["content"].as_str().map(str::to_string).ok_or(format!("the answer holds no words: {text}"))
    })
}

pub(crate) async fn pause(milliseconds: i32) {
    let promise = Promise::new(&mut |done, _| {
        if let Some(window) = web_sys::window() {
            // Fails only for a page that is going away.
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds);
        }
    });
    let _ = JsFuture::from(promise).await;
}
