//! given.rs: what the person hands over: a file they pick, what they paste, where they are.

use channels::{Ask, Got, Sense, Soon, State};
use js_sys::{Function, Promise};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{ClipboardEvent, File, HtmlInputElement, Position, PositionError, PositionOptions};

use crate::media::{bytes, permission_state};
use crate::page::{document, event, has, navigator, said, wait_for};

/// How long a person has to pick or paste.
const A_PERSON: i32 = 60_000;

pub struct Pick;
pub struct Paste;
pub struct Place;

impl Sense for Pick {
    fn name(&self) -> &'static str {
        "file"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { State::WillAsk("you pick the file, each time".into()) })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let input: HtmlInputElement = document().create_element("input").map_err(said)?.unchecked_into();
            input.set_type("file");
            input.click();
            event(&input, &["change", "cancel"], A_PERSON).await?;
            let file = input.files().and_then(|files| files.get(0)).ok_or("no file was picked")?;
            from_file(&file).await
        })
    }
}

impl Sense for Paste {
    fn name(&self) -> &'static str {
        "paste"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async { State::WillAsk("press Try, then ⌘V (Ctrl+V)".into()) })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let pasted: ClipboardEvent = event(&document(), &["paste"], A_PERSON).await?.unchecked_into();
            let holds = pasted.clipboard_data().ok_or("the paste was empty")?;
            if let Some(file) = holds.files().and_then(|files| files.get(0)) {
                return from_file(&file).await;
            }
            let words = holds.get_data("text/plain").map_err(said)?;
            if words.is_empty() {
                return Err("the paste held neither words nor a picture".into());
            }
            let count = words.chars().count();
            Ok(Got::words(words).with("letters", count))
        })
    }
}

impl Sense for Place {
    fn name(&self) -> &'static str {
        "place"
    }

    fn state(&self) -> Soon<'_, State> {
        Box::pin(async {
            if !has(&navigator(), "geolocation") {
                return State::NotHere("this browser cannot say where it is".into());
            }
            permission_state("geolocation").await
        })
    }

    fn run<'a>(&'a self, _: &'a Ask) -> Soon<'a, Result<Got, String>> {
        Box::pin(async {
            let place: Position = wait_for(Ok(where_am_i()?)).await?.unchecked_into();
            let at = place.coords();
            Ok(Got::words(format!("{:.4}, {:.4}", at.latitude(), at.longitude())).with("within", format!("{:.0} m", at.accuracy())))
        })
    }
}

/// The browser's older, callback way of asking, as one promise.
fn where_am_i() -> Result<Promise, String> {
    let asks = navigator().geolocation().map_err(said)?;
    let options = PositionOptions::new();
    options.set_timeout(15_000);
    Ok(Promise::new(&mut |done: Function, failed: Function| {
        let refused = failed.clone();
        let says = Closure::once_into_js(move |problem: PositionError| {
            // Tells the promise, which cannot refuse to be told.
            let _ = refused.call1(&wasm_bindgen::JsValue::NULL, &problem.message().into());
        });
        if let Err(problem) = asks.get_current_position_with_error_callback_and_options(&done, Some(says.unchecked_ref()), &options) {
            let _ = failed.call1(&wasm_bindgen::JsValue::NULL, &problem);
        }
    }))
}

async fn from_file(file: &File) -> Result<Got, String> {
    let mime = if file.type_().is_empty() { "application/octet-stream".into() } else { file.type_() };
    let mut got = Got::of(&mime, bytes(file).await?).with("name", file.name()).with("kind", &mime);
    if mime.starts_with("text/") {
        got.words = String::from_utf8_lossy(&got.bytes).into_owned();
    }
    Ok(got)
}
