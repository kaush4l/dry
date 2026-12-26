//! lent.rs: the ears and the voice of the computer this page is paired with. Where the person picked a model there
//! that listens, or one that speaks, this page uses it in place of the browser's own, which may send the sound to its
//! maker (`src/serve/voice.rs` answers there; `dry_core::remote`, `voice.rs`, has the messages).
//!
//! ```text
//!   Ears (a Listener) ─┬─ lent, and knows the language ─► LiveBy: microphone.rs ─► POST /v1/voice/hear ─► words
//!                      └─ else ─────────────────────────► listener.rs, the browser's recogniser
//!   Mouth (a Speaker) ─┬─ lent ─► SaysBy: POST /v1/voice/say ─► microphone.rs, the loudspeaker
//!                      └─ else ─► speaker.rs, the browser's voices
//! ```
//!
//! What is lent is asked when the page is paired, and again when the person comes back to it.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use dry_core::remote::{HEARD_RATE, HearAsk, HeardThere, Lent, LentModel, MOST_HEARD, SayAsk, VOICE, packed, problem_in, unpacked};
use dry_core::voice::sound::Resampler;
use dry_core::voice::{Away, Can, Heard, HearsLive, Listen, Listener, Live, LiveBy, Made, Said, Say, Says, SaysBy, Sound, Speaker, Voice, Why};
use gpui::App;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::js_sys::{Function, Promise};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::AbortController;

use super::connect;
use super::listener::Page;
use super::microphone::{PageLoudspeaker, PageMicrophone, wakes_at_a_press};
use super::speaker::PageVoice;

/// How long between two pieces of what the microphone hears, in milliseconds. (One is sent once the one before it
/// is answered: a slow network makes them longer, not more.)
const EVERY: i32 = 120;

/// What the computer lends, and what this page is known by there.
#[derive(Clone, PartialEq)]
struct Now {
    token: String,
    lent: Lent,
}

thread_local! {
    static NOW: RefCell<Option<Now>> = const { RefCell::new(None) };
}

fn now() -> Option<Now> {
    NOW.with_borrow(Clone::clone).filter(|now| now.lent.may_use)
}

fn ears_for(language: &str) -> Option<LentModel> {
    now()?.lent.hears.filter(|model| model.knows(language))
}

/// The computer that hears what is dictated in this language, by its name; none: the browser does.
pub fn hears_at(language: &str) -> Option<String> {
    ears_for(language).and_then(|_| now()).map(|now| now.lent.computer)
}

/// Ask now and whenever this page is paired anew or shown again, and show what changed.
pub fn begin(cx: &mut App) {
    wakes_at_a_press();
    let app = cx.to_async();
    let asks = {
        let app = app.clone();
        move || {
            let app = app.clone();
            spawn_local(async move {
                let token = app.update(|cx| connect::computer(cx)).map(|(_, token)| token);
                let found = match token {
                    Some(token) => ask(token).await,
                    None => None,
                };
                if NOW.with_borrow(|now| *now == found) {
                    return;
                }
                NOW.set(found);
                app.update(|cx| {
                    if let Err(problem) = crate::reload(cx) {
                        crate::report(&format!("who listens could not be shown: {problem}"));
                    }
                });
            });
        }
    };
    asks();
    let again = asks.clone();
    cx.observe_global::<crate::chat::ink::Changed>(move |_| again()).detach();
    let shown = Closure::<dyn FnMut()>::new(asks);
    if let Some(window) = web_sys::window() {
        let _ = window.add_event_listener_with_callback("focus", shown.as_ref().unchecked_ref());
    }
    // (`forget`: for as long as the page is open.)
    shown.forget();
}

/// What is lent, and get it ready: the first words then need not wait for a model to be read.
async fn ask(token: String) -> Option<Now> {
    let reply = connect::asked("GET", VOICE, Some(&token), None).await.ok()?;
    let lent: Lent = (reply.status == 200).then(|| serde_json::from_str(&reply.body).ok()).flatten()?;
    if lent.may_use && (lent.hears.is_some() || lent.speaks.is_some()) {
        let _ = connect::asked("POST", &format!("{VOICE}/ready"), Some(&token), None).await;
    }
    Some(Now { token, lent })
}

async fn pause(milliseconds: i32) {
    let waits = Promise::new(&mut |done: Function, _| {
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds);
        }
    });
    let _ = JsFuture::from(waits).await;
}

// ── Listening ────────────────────────────────────────────────────────────

/// Whoever hears best here: chosen anew at each start.
pub struct Ears {
    own: Page,
    lent: LiveBy,
    is_lent: bool,
}

impl Ears {
    pub fn new() -> Ears {
        Ears { own: Page::new(), lent: LiveBy::new(Box::new(PageMicrophone::default()), Box::new(FarEars::default())), is_lent: false }
    }
}

impl Listener for Ears {
    fn can(&self, language: &str) -> Can {
        if ears_for(language).is_some() { self.lent.can(language) } else { self.own.can(language) }
    }

    fn goes_to(&self, language: &str) -> Option<Away> {
        // (To the computer this page belongs to, which the person paired and gave a model to listen with: no other.)
        if ears_for(language).is_some() { None } else { self.own.goes_to(language) }
    }

    fn start(&mut self, ask: &Listen) -> Result<(), Why> {
        let is_lent = ears_for(&ask.language).is_some();
        if is_lent != self.is_lent {
            self.stop();
            self.is_lent = is_lent;
        }
        if is_lent { self.lent.start(ask) } else { self.own.start(ask) }
    }

    fn heard(&mut self) -> Vec<Heard> {
        if self.is_lent { self.lent.heard() } else { self.own.heard() }
    }

    fn stop(&mut self) {
        if self.is_lent { self.lent.stop() } else { self.own.stop() }
    }
}

enum Part {
    Begin(String),
    /// Samples, `HEARD_RATE` a second.
    Sound(Vec<f32>),
    End,
}

/// What is on its way to the computer, and what came back.
#[derive(Default)]
struct Way {
    parts: VecDeque<Part>,
    came: Vec<Result<Live, Why>>,
    /// The listening the computer was last told of.
    listening: String,
    /// It began, and its last words have not come.
    is_open: bool,
    /// Something is asked of it over and over.
    is_asking: bool,
    /// Nobody wants what comes.
    is_forgotten: bool,
}

impl Way {
    /// The next thing to ask: at most `MOST_HEARD` of sound, and nothing of the listening after this one.
    fn next(&mut self) -> HearAsk {
        let mut ask = HearAsk::default();
        // (The next one begins once the last words of this one are here.)
        if !self.is_open && let Some(Part::Begin(language)) = self.parts.front_mut() {
            ask.begin = Some(std::mem::take(language));
            self.parts.pop_front();
            self.listening = format!("{:x}", (web_sys::js_sys::Math::random() * 2f64.powi(52)) as u64);
            self.is_open = true;
        }
        ask.listening = self.listening.clone();
        let (mut sound, most) = (Vec::new(), (HEARD_RATE as f32 * MOST_HEARD) as usize);
        while sound.len() < most {
            match self.parts.front_mut() {
                Some(Part::Sound(more)) => {
                    let room = more.len().min(most - sound.len());
                    sound.extend(more.drain(..room));
                    if more.is_empty() {
                        self.parts.pop_front();
                    }
                }
                Some(Part::End) => {
                    self.parts.pop_front();
                    ask.end = true;
                    break;
                }
                Some(Part::Begin(_)) | None => break,
            }
        }
        ask.sound = STANDARD.encode(packed(&sound));
        ask
    }

    fn took(&mut self, came: Result<HeardThere, Why>) {
        match came {
            Ok(HeardThere { came }) => {
                let came: Vec<Live> = came.into_iter().map(Into::into).collect();
                self.is_open &= !came.contains(&Live::Over);
                self.came.extend(came.into_iter().map(Ok));
            }
            Err(why) => {
                (self.is_open, self.is_forgotten) = (false, true);
                self.came.push(Err(why));
            }
        }
    }

    fn is_done(&self) -> bool {
        self.is_forgotten || (!self.is_open && self.parts.is_empty())
    }
}

#[derive(Default)]
struct FarEars {
    way: Rc<RefCell<Way>>,
    resampler: Option<Resampler>,
}

impl FarEars {
    /// Put this on its way, and see to it that somebody carries it.
    fn give(&self, part: Part) {
        let mut way = self.way.borrow_mut();
        way.parts.push_back(part);
        if !std::mem::replace(&mut way.is_asking, true) {
            spawn_local(carries(Rc::clone(&self.way)));
        }
    }
}

async fn carries(way: Rc<RefCell<Way>>) {
    while !way.borrow().is_done() {
        let ask = way.borrow_mut().next();
        let came = hear(&ask).await;
        way.borrow_mut().took(came);
        pause(EVERY).await;
    }
    way.borrow_mut().is_asking = false;
}

async fn hear(ask: &HearAsk) -> Result<HeardThere, Why> {
    let token = now().ok_or(Why::NotReached)?.token;
    let body = serde_json::to_value(ask).map_err(|problem| Why::Failed(problem.to_string()))?;
    let reply = connect::asked("POST", &format!("{VOICE}/hear"), Some(&token), Some(&body)).await.map_err(Why::Failed)?;
    if reply.status != 200 {
        return Err(Why::Failed(problem_in(&reply).error));
    }
    serde_json::from_str(&reply.body).map_err(|problem| Why::Failed(problem.to_string()))
}

impl HearsLive for FarEars {
    fn can(&self, language: &str) -> Can {
        if ears_for(language).is_some() { Can::Ready } else { Can::NotHere(Why::NotReached) }
    }

    fn goes_to(&self) -> Option<Away> {
        None
    }

    fn begin(&mut self, language: &str) {
        self.resampler = None;
        self.give(Part::Begin(language.to_string()));
    }

    fn more(&mut self, sound: Sound) {
        let samples = self.resampler.get_or_insert_with(|| Resampler::new(sound.rate, HEARD_RATE)).more(&sound.samples);
        if !samples.is_empty() {
            self.give(Part::Sound(samples));
        }
    }

    fn end(&mut self) {
        let last = self.resampler.take().map(Resampler::end).unwrap_or_default();
        self.give(Part::Sound(last));
        self.give(Part::End);
    }

    fn came(&mut self) -> Vec<Result<Live, Why>> {
        std::mem::take(&mut self.way.borrow_mut().came)
    }

    fn forget(&mut self) {
        self.way.borrow_mut().is_forgotten = true;
        self.way = Rc::default();
        self.resampler = None;
    }
}

// ── Speaking ─────────────────────────────────────────────────────────────

pub struct Mouth {
    own: PageVoice,
    lent: SaysBy,
    is_lent: bool,
}

impl Mouth {
    pub fn new() -> Mouth {
        Mouth { own: PageVoice::new(), lent: SaysBy::new(Box::new(FarVoice::default()), Box::new(PageLoudspeaker::default())), is_lent: false }
    }
}

fn voice_for(language: &str) -> bool {
    now().and_then(|now| now.lent.speaks).is_some_and(|model| model.knows(language))
}

impl Speaker for Mouth {
    fn can(&self) -> Can {
        if now().is_some_and(|now| now.lent.speaks.is_some()) { Can::Ready } else { self.own.can() }
    }

    fn voices(&self) -> Vec<Voice> {
        self.own.voices()
    }

    fn say(&mut self, what: &Say) -> Result<(), Why> {
        let is_lent = voice_for(&what.language);
        if is_lent != self.is_lent {
            self.stop();
            self.is_lent = is_lent;
        }
        if is_lent { self.lent.say(what) } else { self.own.say(what) }
    }

    fn expect(&mut self, what: &Say) {
        if self.is_lent && voice_for(&what.language) {
            self.lent.expect(what);
        }
    }

    fn said(&mut self) -> Vec<Said> {
        if self.is_lent { self.lent.said() } else { self.own.said() }
    }

    fn stop(&mut self) {
        if self.is_lent { self.lent.stop() } else { self.own.stop() }
    }
}

/// One sentence the computer makes the sound of. Let go of, it is told to stop.
struct Making {
    what: Say,
    came: Rc<RefCell<VecDeque<Result<Made, Why>>>>,
    stop: Option<AbortController>,
}

impl Drop for Making {
    fn drop(&mut self) {
        if let Some(stop) = &self.stop {
            stop.abort();
        }
    }
}

impl Making {
    fn begin(what: &Say) -> Making {
        let making = Making { what: what.clone(), came: Rc::default(), stop: AbortController::new().ok() };
        let (came, stop) = (Rc::clone(&making.came), making.stop.clone());
        let ask = SayAsk { words: what.words.clone(), language: what.language.clone(), speed: what.speed };
        spawn_local(async move {
            let last = made(&ask, stop, &came).await.map(|()| Made::All);
            came.borrow_mut().push_back(last);
        });
        making
    }
}

async fn made(ask: &SayAsk, stop: Option<AbortController>, came: &RefCell<VecDeque<Result<Made, Why>>>) -> Result<(), Why> {
    let token = now().ok_or(Why::NotReached)?.token;
    let body = serde_json::to_value(ask).map_err(|problem| Why::Failed(problem.to_string()))?;
    let mut comes = Comes::default();
    let signal = stop.as_ref().map(AbortController::signal);
    connect::streamed(&format!("{VOICE}/say"), &token, &body, signal.as_ref(), &mut |chunk| {
        if let Some(sound) = comes.take(chunk) {
            came.borrow_mut().push_back(Ok(Made::Sound(sound)));
        }
    })
    .await
    .map_err(Why::Failed)
}

/// Sound out of the bytes of an answer, however they are cut.
#[derive(Default)]
struct Comes {
    rate: Option<usize>,
    kept: Vec<u8>,
}

impl Comes {
    fn take(&mut self, chunk: &[u8]) -> Option<Sound> {
        self.kept.extend_from_slice(chunk);
        if self.rate.is_none() {
            let head = *self.kept.first_chunk::<4>()?;
            self.kept.drain(..4);
            self.rate = Some(u32::from_le_bytes(head) as usize);
        }
        let whole: Vec<u8> = self.kept.drain(..self.kept.len() / 2 * 2).collect();
        (!whole.is_empty()).then(|| Sound { samples: unpacked(&whole), rate: self.rate.unwrap_or(HEARD_RATE) })
    }
}

#[derive(Default)]
struct FarVoice {
    now: Option<Making>,
    ahead: Option<Making>,
}

impl Says for FarVoice {
    fn can(&self) -> Can {
        Can::Ready
    }

    fn voices(&self) -> Vec<Voice> {
        Vec::new()
    }

    fn say(&mut self, what: &Say) {
        self.now = Some(self.ahead.take().filter(|ahead| ahead.what == *what).unwrap_or_else(|| Making::begin(what)));
    }

    fn expect(&mut self, what: &Say) {
        self.ahead = Some(Making::begin(what));
    }

    fn made(&mut self) -> Option<Result<Made, Why>> {
        self.now.as_ref()?.came.borrow_mut().pop_front()
    }

    fn forget(&mut self) {
        (self.now, self.ahead) = (None, None);
    }
}

// Tests in a real browser (headless Chrome, `cargo test-browser`).
#[cfg(test)]
mod tests {
    use super::*;
    use wasm_bindgen_test::wasm_bindgen_test;

    fn way(parts: Vec<Part>) -> Way {
        Way { parts: parts.into(), ..Way::default() }
    }

    #[wasm_bindgen_test]
    fn what_was_said_goes_in_order_a_second_at_a_time_and_the_next_begins_after_the_last_words() {
        let mut way = way(vec![Part::Begin("en-US".into()), Part::Sound(vec![0.; HEARD_RATE]), Part::Sound(vec![0.; 100]), Part::End, Part::Begin("de-DE".into())]);
        let first = way.next();
        assert_eq!((first.begin.as_deref(), first.end), (Some("en-US"), false));
        assert_eq!(STANDARD.decode(&first.sound).unwrap().len(), HEARD_RATE * 2);
        let second = way.next();
        assert_eq!((second.begin, second.end, second.listening == first.listening), (None, true, true));
        let waits = way.next();
        assert_eq!((waits.begin, waits.sound.as_str(), waits.end), (None, "", false), "the last words of the first are still to come");
        way.took(Ok(HeardThere { came: vec![Live::Over.into()] }));
        let next = way.next();
        assert!(next.begin.as_deref() == Some("de-DE") && next.listening != first.listening);
    }

    #[wasm_bindgen_test]
    fn after_a_problem_nothing_more_is_asked() {
        let mut way = way(vec![Part::Begin("en-US".into())]);
        way.next();
        way.took(Err(Why::NotReached));
        assert!(way.is_done() && way.came == [Err(Why::NotReached)]);
    }

    #[wasm_bindgen_test]
    fn sound_is_whole_however_its_bytes_are_cut() {
        let bytes: Vec<u8> = 24_000u32.to_le_bytes().into_iter().chain(packed(&[0.5, -0.5, 0.25])).collect();
        for cut in 1..bytes.len() {
            let mut comes = Comes::default();
            let sounds: Vec<Sound> = bytes.chunks(cut).filter_map(|chunk| comes.take(chunk)).collect();
            assert!(sounds.iter().all(|sound| sound.rate == 24_000), "{cut}");
            assert_eq!(sounds.iter().map(|sound| sound.samples.len()).sum::<usize>(), 3, "{cut}");
        }
    }
}
