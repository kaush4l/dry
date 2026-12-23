//! page.rs: the few things every channel asks of the browser: its window, a wait, and an error in words.

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Document, Element, Event, EventTarget, MediaDevices, MediaStream, MediaStreamTrack, Navigator, Window};

pub fn window() -> Window {
    web_sys::window().expect("this runs in a page")
}

pub fn document() -> Document {
    window().document().expect("a page has a document")
}

pub fn navigator() -> Navigator {
    window().navigator()
}

/// Milliseconds since the page was opened.
pub fn now() -> f64 {
    window().performance().map_or(0.0, |clock| clock.now())
}

pub fn devices() -> Result<MediaDevices, String> {
    if !has(&navigator(), "mediaDevices") {
        return Err("this page is not served from an address the browser trusts (https or localhost)".into());
    }
    navigator().media_devices().map_err(said)
}

/// Whether the browser has this part at all: a phone's has no screen picture, an old one no speech.
pub fn has(owner: &JsValue, part: &str) -> bool {
    Reflect::get(owner, &part.into()).is_ok_and(|value| !value.is_undefined() && !value.is_null())
}

pub fn set(owner: &JsValue, part: &str, value: impl Into<JsValue>) {
    // Fails only on a sealed object; these are always ones made here.
    let _ = Reflect::set(owner, &part.into(), &value.into());
}

/// A browser's error in words a person understands.
pub fn said(problem: JsValue) -> String {
    let part = |name: &str| Reflect::get(&problem, &name.into()).ok().and_then(|value| value.as_string()).unwrap_or_default();
    let (name, message) = (part("name"), part("message"));
    match name.as_str() {
        "NotAllowedError" => format!("not allowed: you, the browser or the system said no ({message})"),
        "NotFoundError" => "there is no such device here".into(),
        "NotReadableError" => format!("the device is there but did not open; another program may be using it ({message})"),
        "" => problem.as_string().unwrap_or_else(|| format!("{problem:?}")),
        _ => format!("{name}: {message}"),
    }
}

pub async fn wait_for(promise: Result<Promise, JsValue>) -> Result<JsValue, String> {
    JsFuture::from(promise.map_err(said)?).await.map_err(said)
}

pub async fn pause(milliseconds: i32) {
    let promise = Promise::new(&mut |done, _| {
        // Fails only for a page that is going away.
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds);
    });
    let _ = JsFuture::from(promise).await;
}

/// The first of these events to happen, or an error when none has by then.
pub async fn event(from: &EventTarget, names: &[&str], within: i32) -> Result<Event, String> {
    let mut heard: Option<Function> = None;
    let promise = Promise::new(&mut |done: Function, _| {
        for name in names {
            // Fails only for a listener that is not a function.
            let _ = from.add_event_listener_with_callback(name, &done);
        }
        let _ = window().set_timeout_with_callback_and_timeout_and_arguments_0(&done, within);
        heard = Some(done);
    });
    let came = JsFuture::from(promise).await.map_err(said)?;
    for name in names {
        if let Some(heard) = &heard {
            let _ = from.remove_event_listener_with_callback(name, heard);
        }
    }
    came.dyn_into::<Event>().map_err(|_| format!("nothing came in {} seconds", within / 1000))
}

/// A device that is open, and the red line that says so. Dropping it stops the device and takes the
/// line away, so every way out of a function, an error too, closes it. (Drop: Java's close() in a
/// try-with-resources, called by the language.)
pub struct Opened {
    pub stream: MediaStream,
    mark: Option<Element>,
}

impl Opened {
    pub fn new(stream: MediaStream, says: &str) -> Self {
        Opened { stream, mark: mark(says) }
    }

    pub fn track(&self) -> Result<MediaStreamTrack, String> {
        self.stream.get_tracks().get(0).dyn_into().map_err(|_| "the device opened with nothing in it".into())
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        for track in self.stream.get_tracks().iter() {
            track.unchecked_into::<MediaStreamTrack>().stop();
        }
        if let Some(mark) = &self.mark {
            mark.remove();
        }
    }
}

fn mark(says: &str) -> Option<Element> {
    let line = document().create_element("p").ok()?;
    line.set_text_content(Some(&format!("● {says} is on")));
    document().get_element_by_id("on")?.append_child(&line).ok()?;
    Some(line)
}
