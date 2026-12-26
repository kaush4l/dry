//! listener.rs: hearing in a browser: its own recogniser for the words, and the microphone beside it
//! for the level, which the recogniser does not tell.
//!
//! ```text
//!   SpeechRecognition ──result──► the phrase, final or not ──┐
//!        └─ ends by itself after a while ─► started again    ├─► heard()
//!   getUserMedia ─► AnalyserNode ──asked at each look──► level ┘
//! ```
//!
//! It is asked to recognise on this device (`processLocally`), where the browser has that for the
//! language already. Everywhere else the sound goes to the browser's maker: `goes_to` says so, and
//! the page asks the person first. Two names in it are the browser's old and new one for the same.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use dry_core::voice::{self, Away, Can, Heard, LANGUAGES, Listen, Listener, Why};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::js_sys::{Array, Function, Object, Promise, Reflect};
use web_sys::{AnalyserNode, AudioContext, MediaStream, MediaStreamConstraints, MediaStreamTrack};

/// The recogniser's names, the new one first.
const NAMES: [&str; 2] = ["SpeechRecognition", "webkitSpeechRecognition"];
/// How many times in a row it may end with nothing heard at once after its start, before it is given up.
const FAILURES: usize = 3;
/// It ended at once: sooner than this after its start, in milliseconds.
const AT_ONCE: f64 = 500.;

#[wasm_bindgen]
extern "C" {
    /// The browser's recogniser. (web-sys has it by one of its two names only.)
    #[derive(Clone)]
    type Recogniser;
    #[wasm_bindgen(method, setter)]
    fn set_lang(this: &Recogniser, language: &str);
    #[wasm_bindgen(method, setter)]
    fn set_continuous(this: &Recogniser, is: bool);
    #[wasm_bindgen(method, setter, js_name = interimResults)]
    fn set_interim_results(this: &Recogniser, are: bool);
    #[wasm_bindgen(method, setter, js_name = processLocally)]
    fn set_process_locally(this: &Recogniser, is: bool);
    #[wasm_bindgen(method, setter)]
    fn set_onresult(this: &Recogniser, tell: Option<&Function>);
    #[wasm_bindgen(method, setter)]
    fn set_onerror(this: &Recogniser, tell: Option<&Function>);
    #[wasm_bindgen(method, setter)]
    fn set_onend(this: &Recogniser, tell: Option<&Function>);
    #[wasm_bindgen(method, catch)]
    fn start(this: &Recogniser) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    fn stop(this: &Recogniser) -> Result<(), JsValue>;
    #[wasm_bindgen(method, catch)]
    fn abort(this: &Recogniser) -> Result<(), JsValue>;
}

thread_local! {
    /// Whether each language is recognised on this device, once the browser answered.
    static ON_DEVICE: RefCell<BTreeMap<String, bool>> = const { RefCell::new(BTreeMap::new()) };
    /// How often it was asked. An answer can take seconds: one to an older asking does not count.
    static ASKED: Cell<usize> = const { Cell::new(0) };
    /// The person allowed the microphone to this page.
    static ALLOWED: RefCell<bool> = const { RefCell::new(false) };
}

#[derive(Default)]
pub struct Page {
    /// Until the last words after a stop came.
    open: Option<Open>,
}

/// What the browser's calls write to.
#[derive(Default)]
struct Ear {
    heard: Vec<Heard>,
    /// The phrase not final yet.
    open: String,
    /// It was asked to stop: the next end is the end.
    stops: bool,
    began: f64,
    failures: usize,
    problem: Option<Why>,
    language: String,
    microphone: Option<Meter>,
}

struct Open {
    recogniser: Recogniser,
    ear: Rc<RefCell<Ear>>,
    /// The browser calls these until the recogniser is let go of.
    _calls: [Closure<dyn FnMut(JsValue)>; 3],
}

impl Page {
    pub fn new() -> Page {
        // Asked early: the answer takes a moment, and a press waits for none. Asked anew each time: a
        // language may have been fetched since.
        let asking = ASKED.get() + 1;
        ASKED.set(asking);
        LANGUAGES.iter().for_each(|(code, _)| look_whether_on_device(code, asking));
        Page::default()
    }
}

impl Listener for Page {
    fn can(&self, _: &str) -> Can {
        let Some(window) = web_sys::window() else { return Can::NotHere(Why::NotInThisBrowser) };
        if !window.is_secure_context() {
            return Can::NotHere(Why::NotTrusted);
        }
        match (constructor(), ALLOWED.with(|allowed| *allowed.borrow())) {
            (None, _) => Can::NotHere(Why::NotInThisBrowser),
            (Some(_), true) => Can::Ready,
            (Some(_), false) => Can::WillAsk,
        }
    }

    fn goes_to(&self, language: &str) -> Option<Away> {
        (!is_on_device(language)).then_some(Away::Maker)
    }

    fn start(&mut self, ask: &Listen) -> Result<(), Why> {
        self.open = None;
        let recogniser = made().ok_or(Why::NotInThisBrowser)?;
        recogniser.set_lang(&ask.language);
        recogniser.set_continuous(true);
        recogniser.set_interim_results(true);
        if is_on_device(&ask.language) {
            recogniser.set_process_locally(true);
        }
        let ear = Rc::new(RefCell::new(Ear { began: web_sys::js_sys::Date::now(), language: ask.language.clone(), ..Ear::default() }));
        let calls = calls(&recogniser, &ear);
        recogniser.start().map_err(|problem| Why::Failed(name_of(&problem)))?;
        spawn_local(open_the_microphone(Rc::downgrade(&ear)));
        self.open = Some(Open { recogniser, ear, _calls: calls });
        Ok(())
    }

    fn heard(&mut self) -> Vec<Heard> {
        let Some(ear) = self.open.as_ref().map(|open| open.ear.clone()) else { return Vec::new() };
        let mut ear = ear.borrow_mut();
        let mut heard: Vec<Heard> = ear.microphone.as_mut().map(|meter| Heard::Level(meter.level())).into_iter().collect();
        heard.append(&mut ear.heard);
        if matches!(heard.last(), Some(Heard::Ended(_))) {
            self.open = None;
        }
        heard
    }

    fn stop(&mut self) {
        let Some(open) = &self.open else { return };
        let mut ear = open.ear.borrow_mut();
        ear.stops = true;
        ear.microphone = None;
        drop(ear);
        // (One that stopped by itself this moment says so: its end still comes, or is given up on.)
        let _ = open.recogniser.stop();
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.recogniser.set_onresult(None);
        self.recogniser.set_onerror(None);
        self.recogniser.set_onend(None);
        // It may be over already.
        let _ = self.recogniser.abort();
    }
}

fn constructor() -> Option<Function> {
    let window = web_sys::window()?;
    NAMES.iter().find_map(|name| Reflect::get(&window, &(*name).into()).ok()?.dyn_into().ok())
}

fn made() -> Option<Recogniser> {
    Some(Reflect::construct(&constructor()?, &Array::new()).ok()?.unchecked_into())
}

/// Have the recogniser tell the ear what it hears, and go on when it ends by itself.
fn calls(recogniser: &Recogniser, ear: &Rc<RefCell<Ear>>) -> [Closure<dyn FnMut(JsValue)>; 3] {
    let of = |tell: fn(&mut Ear, &JsValue)| {
        let ear = ear.clone();
        Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| tell(&mut ear.borrow_mut(), &event))
    };
    let (result, error) = (of(Ear::takes), of(Ear::fails));
    let (ear, again) = (ear.clone(), recogniser.clone());
    let end = Closure::<dyn FnMut(JsValue)>::new(move |_| {
        let goes_on = ear.borrow_mut().ends(web_sys::js_sys::Date::now());
        if goes_on && let Err(problem) = again.start() {
            ear.borrow_mut().heard.push(Heard::Ended(Some(Why::Failed(name_of(&problem)))));
        }
    });
    recogniser.set_onresult(Some(result.as_ref().unchecked_ref()));
    recogniser.set_onerror(Some(error.as_ref().unchecked_ref()));
    recogniser.set_onend(Some(end.as_ref().unchecked_ref()));
    [result, error, end]
}

impl Ear {
    /// A result: from `resultIndex` on, the phrases that changed. Those not final are one, said now.
    fn takes(&mut self, event: &JsValue) {
        let (from, results) = (number(event, "resultIndex"), get(event, "results"));
        self.open.clear();
        self.failures = 0;
        for at in from..number(&results, "length") {
            let result = get(&results, &at.to_string());
            let words = get(&get(&result, "0"), "transcript").as_string().unwrap_or_default();
            if get(&result, "isFinal").is_truthy() {
                self.heard.push(Heard::Words { words: words.trim().to_string(), is_final: true });
            } else {
                self.open.push_str(&words);
            }
        }
        if !self.open.trim().is_empty() {
            self.heard.push(Heard::Words { words: self.open.trim().to_string(), is_final: false });
        }
    }

    fn fails(&mut self, event: &JsValue) {
        let name = get(event, "error").as_string().unwrap_or_default();
        self.problem = match name.as_str() {
            // Nobody spoke, or it was let go of: nothing is wrong.
            "no-speech" | "aborted" => None,
            "not-allowed" | "service-not-allowed" => Some(Why::MicrophoneOff),
            "audio-capture" => Some(Why::NoMicrophone),
            "network" => Some(Why::NotReached),
            "language-not-supported" => Some(Why::NotThisLanguage(language_name(&self.language))),
            _ => Some(Why::Failed(name)),
        };
    }

    /// It ended. True: it is to be started again, since it was not asked to.
    fn ends(&mut self, now: f64) -> bool {
        let open = std::mem::take(&mut self.open);
        if !open.trim().is_empty() {
            self.heard.push(Heard::Words { words: open.trim().to_string(), is_final: true });
        }
        self.failures = if now - self.began < AT_ONCE { self.failures + 1 } else { 0 };
        let why = self.problem.take().or_else(|| (self.failures >= FAILURES).then_some(Why::NotReached));
        if self.stops || why.is_some() {
            self.heard.push(Heard::Ended(why.filter(|_| !self.stops)));
            return false;
        }
        self.began = now;
        true
    }
}

// ── The level ────────────────────────────────────────────────────────────

/// The microphone, open for its level alone; closed when it is let go of.
struct Meter {
    stream: MediaStream,
    context: AudioContext,
    analyser: AnalyserNode,
    samples: Vec<f32>,
}

impl Meter {
    fn level(&mut self) -> f32 {
        self.analyser.get_float_time_domain_data(&mut self.samples);
        voice::level(&self.samples)
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        close(&self.stream);
        // (It is closed in its own time.)
        let _ = self.context.close();
    }
}

pub(super) fn close(stream: &MediaStream) {
    stream.get_tracks().iter().for_each(|track| track.unchecked_into::<MediaStreamTrack>().stop());
}

pub(super) fn was_allowed() -> bool {
    ALLOWED.with(|allowed| *allowed.borrow())
}

/// The person allowed the microphone to this page.
pub(super) fn is_allowed() {
    ALLOWED.with(|allowed| *allowed.borrow_mut() = true);
}

/// Open the microphone for its level. Refused, the recogniser cannot listen either, and says why. With
/// no level for another reason the words still come.
async fn open_the_microphone(ear: Weak<RefCell<Ear>>) {
    let opened = opened().await;
    let still = ear.upgrade().filter(|ear| !ear.borrow().stops);
    match (opened, still) {
        (Ok(stream), Some(ear)) => {
            is_allowed();
            ear.borrow_mut().microphone = metered(stream).ok();
        }
        // Stopped before the person answered.
        (Ok(stream), None) => close(&stream),
        (Err(problem), Some(ear)) if name_of(&problem) == "NotAllowedError" => ear.borrow_mut().problem = Some(Why::MicrophoneOff),
        (Err(_), _) => {}
    }
}

pub(super) async fn opened() -> Result<MediaStream, JsValue> {
    let devices = web_sys::window().ok_or("there is no page")?.navigator().media_devices()?;
    let wanted = MediaStreamConstraints::new();
    wanted.set_audio(&JsValue::TRUE);
    Ok(JsFuture::from(devices.get_user_media_with_constraints(&wanted)?).await?.unchecked_into())
}

fn metered(stream: MediaStream) -> Result<Meter, JsValue> {
    let made = || -> Result<(AudioContext, AnalyserNode), JsValue> {
        let context = AudioContext::new()?;
        let analyser = context.create_analyser()?;
        context.create_media_stream_source(&stream)?.connect_with_audio_node(&analyser)?;
        Ok((context, analyser))
    };
    let (context, analyser) = made().inspect_err(|_| close(&stream))?;
    let samples = vec![0.; analyser.fft_size() as usize];
    // (Moved, not cloned: the browser's `clone` opens a second microphone.)
    Ok(Meter { stream, context, analyser, samples })
}

// ── Where it is recognised ───────────────────────────────────────────────

fn is_on_device(language: &str) -> bool {
    ON_DEVICE.with(|known| known.borrow().get(language) == Some(&true))
}

/// Ask the browser whether it recognises this language on the device now. Nothing is downloaded: a
/// language it only could fetch does not count.
fn look_whether_on_device(language: &str, asking: usize) {
    let Some(asked) = ask_whether_available(language) else { return };
    let language = language.to_string();
    spawn_local(async move {
        // One that cannot say does not do it.
        let is_here = JsFuture::from(asked).await.is_ok_and(|said| said.as_string().as_deref() == Some("available"));
        if ASKED.get() == asking {
            ON_DEVICE.with(|known| known.borrow_mut().insert(language, is_here));
        }
    });
}

fn ask_whether_available(language: &str) -> Option<Promise> {
    let constructor = constructor()?;
    let available: Function = Reflect::get(&constructor, &"available".into()).ok()?.dyn_into().ok()?;
    let wanted = Object::new();
    Reflect::set(&wanted, &"langs".into(), &Array::of1(&language.into())).ok()?;
    Reflect::set(&wanted, &"processLocally".into(), &JsValue::TRUE).ok()?;
    available.call1(&constructor, &wanted).ok()?.dyn_into().ok()
}

// ── Reading what the browser gives ───────────────────────────────────────

fn get(from: &JsValue, name: &str) -> JsValue {
    Reflect::get(from, &name.into()).unwrap_or(JsValue::UNDEFINED)
}

fn number(from: &JsValue, name: &str) -> u32 {
    get(from, name).as_f64().unwrap_or_default() as u32
}

pub(super) fn name_of(problem: &JsValue) -> String {
    get(problem, "name").as_string().unwrap_or_else(|| "the browser did not say why".to_string())
}

fn language_name(code: &str) -> String {
    LANGUAGES.iter().find(|(one, _)| *one == code).map_or(code, |(_, name)| name).to_string()
}
