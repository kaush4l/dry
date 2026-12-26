//! Connect, in a browser page: this page as a client of the dry that served
//! it. What `connect/` and `dry-client` are for a computer: the same mirror
//! and the same requests (`dry_core::remote`), sent with the page's own
//! `fetch`. A page talks to one server only, the one it came from: the
//! browser checks that server's key, and the server's own rules let the page
//! reach nothing else.
//!
//! ```text
//!   the page opens ──► GET /v1/hello ──► no dry answers: this page has no computer, and says so
//!                                   └──► a dry: its name
//!   its address ends in #pair=CODE ──► POST /v1/pair ──► client/page.json (the token is in it)
//!   reload ──► keep_up ──► nothing kept: the page's own instances
//!                      └─► kept: the mirror, fed by GET /v1/events; actions are posted
//! ```
//!
//! The person opens the link the computer shows, once: that is their yes.
//! The code leaves the address bar at once, and works once.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use dry_core::engine::wire::Growing;
use dry_core::instances::{Action, Begin, Instances, Link, Shown, Status, Summary};
use dry_core::remote::{Code, Hello, Mirror, PROTOCOL, PairAsk, Paired, Problem, Reader, Reply, answered, not_sent, other_protocol, post_for, problem_in, wait_before};
use dry_core::ui::{Language, Word, word};
use gpui::{App, AsyncApp, Global};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::{Closure, JsValue};
use wasm_bindgen_futures::{JsFuture, js_sys, spawn_local};
use web_sys::{AbortController, AbortSignal, Headers, RequestInit, RequestRedirect, Response};

use super::fetch::read_chunks;
use super::{said, save_in_line};
use crate::chat::ink::Changed;
use crate::instances::pictures::{At, Place};
use crate::instances::steered::Steered;
use crate::network::LinkCard;
use crate::store::Store;
use crate::{StateSource, reload, report};

/// What was paired with, kept to connect again at the next visit. It holds
/// the token the server knows this page by.
pub const PAIRED: &str = "client/page.json";

/// How this page is named on the server.
const DEVICE: &str = "a browser";

/// The most of one answer that is taken; a stream has no such end.
const MOST_OF_AN_ANSWER: usize = 8 * 1024 * 1024;

/// What is kept of a pairing.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Kept {
    token: String,
    /// The computer's name.
    name: String,
}

/// The computer this page came from, and what is mirrored of it. Set once,
/// by `begin`.
pub struct Showing {
    /// Its name, once it said hello; none while it is not known, or there is none.
    computer: Option<String>,
    far: Option<Far>,
    /// The pairing that failed last, and why.
    failed: Option<String>,
}

impl Global for Showing {}

struct Far {
    kept: Kept,
    // (`Rc<RefCell<…>>`: one mirror shared by the page and its loop, both on the page's one thread.)
    mirror: Rc<RefCell<Mirror>>,
    stop: AbortController,
    app: AsyncApp,
}

/// The far instances, while this page is paired.
pub fn far(cx: &App) -> Option<&dyn Steered> {
    let far = cx.try_global::<Showing>()?.far.as_ref()?;
    Some(far as &dyn Steered)
}

/// The computer that works for this page: its name, and the token this page is known by there.
pub fn computer(cx: &App) -> Option<(String, String)> {
    let far = cx.try_global::<Showing>()?.far.as_ref()?;
    Some((far.kept.name.clone(), far.kept.token.clone()))
}

/// What the computer that served this page knows it by, as it is kept, before anything runs.
pub fn token(store: &dyn Store) -> Option<String> {
    let kept: Kept = serde_json::from_slice(&store.read_bytes(PAIRED).ok()??).ok()?;
    Some(kept.token)
}

/// Ask who served this page, and pair when its address carries a code; also
/// when the person opens such a link in this tab later.
pub fn begin(cx: &mut App) {
    cx.set_global(Showing { computer: None, far: None, failed: None });
    if let Some(StateSource::Kept(store)) = cx.try_global::<StateSource>() {
        let store = Rc::clone(store);
        keep_up(cx, store.as_ref());
    }
    let app = cx.to_async();
    let again = app.clone();
    let hears = Closure::<dyn FnMut()>::new(move || spawn_local(pair_by_the_address(again.clone())));
    if let Some(window) = web_sys::window() {
        let _ = window.add_event_listener_with_callback("hashchange", hears.as_ref().unchecked_ref());
    }
    // (`forget`: heard for as long as the page is open.)
    hears.forget();
    spawn_local(async move {
        let Ok(reply) = asked("GET", "/v1/hello", None, None).await else { return };
        // (Any other site answers something that is no `Hello`.)
        let Ok(hello) = serde_json::from_str::<Hello>(&reply.body) else { return };
        app.update(|cx| {
            let showing = cx.global_mut::<Showing>();
            showing.computer = Some(hello.name);
            if hello.protocol != PROTOCOL {
                showing.failed = Some(other_protocol(hello.protocol));
            }
            show(cx);
        });
        pair_by_the_address(app).await;
    });
}

/// The code at the end of the page's address, taken out of it.
fn code_in_the_address() -> Option<String> {
    let window = web_sys::window()?;
    let hash = window.location().hash().ok()?;
    let code = hash.trim_start_matches('#').split('&').find_map(|pair| pair.strip_prefix("pair="))?.to_string();
    let bare = format!("{}{}", window.location().pathname().ok()?, window.location().search().ok()?);
    // A code in the address bar would be shared with the address, and kept in the history.
    let _ = window.history().ok()?.replace_state_with_url(&JsValue::NULL, "", Some(&bare));
    (!code.is_empty()).then_some(code)
}

async fn pair_by_the_address(app: AsyncApp) {
    let Some(code) = code_in_the_address() else { return };
    let paired = pair(code).await;
    let is_paired = app.update(|cx| {
        let written = paired.and_then(|kept| write(cx, &kept));
        let is_paired = written.is_ok();
        cx.global_mut::<Showing>().failed = written.err();
        show(cx);
        save_in_line(cx);
        is_paired
    });
    // Its agents and chats are the computer's from now on: which they are is settled as the page starts.
    if is_paired && super::is_saved(&app).await {
        let _ = web_sys::window().map(|window| window.location().reload());
    }
}

async fn pair(code: String) -> Result<Kept, String> {
    let ask = serde_json::to_value(PairAsk { code, device: DEVICE.to_string() }).map_err(|problem| problem.to_string())?;
    let reply = asked("POST", "/v1/pair", None, Some(&ask)).await?;
    answered(&reply).map_err(|problem| problem.error)?;
    let paired: Paired = serde_json::from_str(&reply.body).map_err(|problem| format!("What the computer answered to the code does not read: {problem}"))?;
    match paired.protocol == PROTOCOL {
        true => Ok(Kept { token: paired.token, name: paired.name }),
        false => Err(other_protocol(paired.protocol)),
    }
}

fn write(cx: &App, kept: &Kept) -> Result<(), String> {
    let Some(StateSource::Kept(store)) = cx.try_global::<StateSource>() else { return Err("the page has no state".to_string()) };
    store.write_bytes(PAIRED, &serde_json::to_vec(kept).map_err(|problem| problem.to_string())?)
}

fn show(cx: &mut App) {
    if let Err(problem) = reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
}

/// Make what is mirrored agree with what is kept as paired. Does nothing
/// until `begin` was called.
pub fn keep_up(cx: &mut App, store: &dyn Store) {
    if !cx.has_global::<Showing>() {
        return;
    }
    let kept: Option<Kept> = store.read_bytes(PAIRED).ok().flatten().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let app = cx.to_async();
    if cx.global::<Showing>().far.as_ref().map(|far| &far.kept) == kept.as_ref() {
        return;
    }
    let before = cx.global_mut::<Showing>().far.take();
    if let Some(before) = &before {
        before.stop.abort();
    }
    if before.is_some() && kept.is_none() {
        begin_anew_apart(app.clone());
    }
    // (The models it thinks with there can be asked, or not any more.)
    cx.set_global(Changed);
    let (Some(kept), Ok(stop)) = (kept, AbortController::new()) else { return };
    let mirror = Rc::new(RefCell::new(Mirror::new(&place())));
    cx.global_mut::<Showing>().far = Some(Far { kept: kept.clone(), mirror: Rc::clone(&mirror), stop: stop.clone(), app: app.clone() });
    spawn_local(follow(kept.token, mirror, stop.signal(), app));
}

/// The pairing was ended: from the next start of the page on, its agents and chats are this browser's own again.
fn begin_anew_apart(app: AsyncApp) {
    engine::store::sqlite::board::part();
    spawn_local(async move {
        app.update(save_in_line);
        if super::is_saved(&app).await {
            let _ = web_sys::window().map(|window| window.location().reload());
        }
    });
}

/// The words of `phone.js`, by the names it has for them.
const PHONES: [(&str, Word); 12] = [
    ("device", word::PERMISSIONS_DEVICE),
    ("not-paired", word::PHONE_NOT_PAIRED),
    ("example", word::PHONE_EXAMPLE),
    ("no-code", word::PHONE_NO_CODE),
    ("pair", word::PHONE_PAIR),
    ("not-now", word::PHONE_NOT_NOW),
    ("ask", word::PHONE_ASK),
    ("turn-on", word::PHONE_TURN_ON),
    ("failed", word::PHONE_FAILED),
    ("on", word::PHONE_ON),
    ("keep", word::PHONE_KEEP),
    ("turn-off", word::PERMISSIONS_TURN_OFF),
];

/// They in one language, as JSON.
pub fn phones_words(language: &Language) -> String {
    let words: BTreeMap<&str, &str> = PHONES.iter().map(|(name, word)| (*name, language.say(*word))).collect();
    serde_json::json!(words).to_string()
}

/// After each reload: `phone.js`, beside the app, asks for the notices this page may take, and for the link where a
/// page is not paired. It has whom this page is paired as, its words in the language shown, and why the last code
/// was not taken.
pub fn tell_the_phone(cx: &App) {
    let Some(showing) = cx.try_global::<Showing>() else { return };
    let text = |words: Option<&str>| words.map_or(JsValue::NULL, JsValue::from_str);
    let words = phones_words(crate::chat::ink::language(cx));
    let given = js_sys::Array::of3(&text(showing.far.as_ref().map(|far| far.kept.token.as_str())), &text(Some(&words)), &text(showing.failed.as_deref()));
    if let Some(told) = super::of_the_page("dryPaired") {
        let _ = told.apply(&JsValue::NULL, &given);
    }
}

/// The server's stream, until this page lets go of it or is removed there.
async fn follow(token: String, mirror: Rc<RefCell<Mirror>>, stop: AbortSignal, app: AsyncApp) {
    let mut tries = 0;
    loop {
        let heard = std::cell::Cell::new(false);
        let ended = follow_once(&token, &mirror, &stop, &heard, &app).await;
        if stop.aborted() {
            return;
        }
        changed(&mirror, &app, |mirror| match ended {
            Ok(()) => mirror.lost("The server ended the connection."),
            Err(problem) => {
                let why = problem.error.clone();
                if problem.code == Code::NotPaired {
                    mirror.refused(problem);
                }
                mirror.lost(&why);
            }
        });
        if mirror.borrow().is_removed() {
            return;
        }
        if heard.get() {
            tries = 0;
        }
        let wait = app.update(|cx| cx.background_executor().timer(wait_before(tries)));
        wait.await;
        if stop.aborted() {
            return;
        }
        tries = tries.saturating_add(1);
    }
}

async fn follow_once(token: &str, mirror: &Rc<RefCell<Mirror>>, stop: &AbortSignal, heard: &std::cell::Cell<bool>, app: &AsyncApp) -> Result<(), Problem> {
    let response = sent("GET", "/v1/events", Some(token), None, Some(stop)).await.map_err(|why| Problem::new(Code::Unknown, why))?;
    if response.status() != 200 {
        return Err(problem_in(&reply_of(&response).await.map_err(|why| Problem::new(Code::Unknown, why))?));
    }
    // (Each time the computer is reached, a phone's page that was asleep too: another model may think there by now.)
    app.update(crate::models::paired::take_the_picked);
    let mut reader = Reader::new();
    // (What is read is not gathered: a stream has no end.)
    read_chunks(&response, "The computer", None, &mut |chunk| {
        for (name, data) in reader.feed(chunk) {
            heard.set(true);
            changed(mirror, app, |mirror| {
                mirror.took(&name, &data);
            });
        }
    })
    .await
    .map(|_| ())
    .map_err(|why| Problem::new(Code::Unknown, why))
}

/// Change the mirror, and show it when its version grew.
fn changed(mirror: &Rc<RefCell<Mirror>>, app: &AsyncApp, how: impl FnOnce(&mut Mirror)) {
    let before = mirror.borrow().version;
    how(&mut mirror.borrow_mut());
    if mirror.borrow().version != before {
        // (Later: this may be called while the app is at work.)
        let app = app.clone();
        spawn_local(async move { app.update(show) });
    }
}

/// What the connection card shows now.
pub fn card(cx: &App) -> LinkCard {
    let Some(showing) = cx.try_global::<Showing>() else { return LinkCard::default() };
    if let Some(why) = &showing.failed {
        let link = Link::Lost { to: place(), why: why.clone() };
        return LinkCard { cannot: None, link, name: showing.computer.clone().unwrap_or_default(), ..LinkCard::default() };
    }
    match (&showing.far, &showing.computer) {
        (Some(far), _) => {
            let mirror = far.mirror.borrow();
            let name = if mirror.name.is_empty() { far.kept.name.clone() } else { mirror.name.clone() };
            LinkCard { cannot: None, link: mirror.link.clone(), name, notes: mirror.notes.clone(), ..LinkCard::default() }
        }
        (None, Some(_)) => LinkCard { cannot: Some(word::HOST_PAGE_NOT_PAIRED), ..LinkCard::default() },
        (None, None) => LinkCard::default(),
    }
}

/// Where this page came from: `192.168.1.20:8443`.
fn place() -> String {
    web_sys::window().and_then(|window| window.location().host().ok()).unwrap_or_default()
}

/// Forget the pairing: the instances shown are this page's own again. The
/// server keeps this page in its list until it is removed there, and sends
/// it no more notices: `phone.js`, told of it, has them end.
pub fn disconnect(store: &dyn Store) -> Result<String, String> {
    let paired = store.read_bytes(PAIRED)?.is_some();
    store.remove_bytes(PAIRED)?;
    Ok(if paired { "disconnected: the instances shown are this page's own".to_string() } else { "not connected to a server".to_string() })
}

/// One request to the computer this page came from, and its whole answer.
pub async fn asked(method: &str, path: &str, token: Option<&str>, body: Option<&Value>) -> Result<Reply, String> {
    reply_of(&sent(method, path, token, body, None).await?).await
}

/// One request to it whose answer comes for a while: each piece is given to `heard` as it comes.
pub async fn streamed(path: &str, token: &str, body: &Value, stop: Option<&AbortSignal>, heard: &mut dyn FnMut(&[u8])) -> Result<(), String> {
    let response = sent("POST", path, Some(token), Some(body), stop).await?;
    if response.status() != 200 {
        return Err(problem_in(&reply_of(&response).await?).error);
    }
    read_chunks(&response, "The computer", None, heard).await.map(|_| ())
}

async fn reply_of(response: &Response) -> Result<Reply, String> {
    let body = read_chunks(response, "The computer", Some(MOST_OF_AN_ANSWER), &mut |_| {}).await?;
    Ok(Reply { status: response.status(), body: String::from_utf8_lossy(&body).to_string() })
}

// (The path only: it goes where the page came from, and nowhere else.)
async fn sent(method: &str, path: &str, token: Option<&str>, body: Option<&Value>, stop: Option<&AbortSignal>) -> Result<Response, String> {
    let window = web_sys::window().ok_or("This page has no window.")?;
    let headers = Headers::new().map_err(|problem| said("the request's headers could not be made", &problem))?;
    let token = token.map(|token| ("authorization", format!("Bearer {token}")));
    for (name, value) in token.into_iter().chain(body.map(|_| ("content-type", "application/json".to_string()))) {
        headers.set(name, &value).map_err(|problem| said(&format!("the header {name} could not be set"), &problem))?;
    }
    let init = RequestInit::new();
    init.set_method(method);
    init.set_headers(&headers);
    init.set_redirect(RequestRedirect::Error);
    init.set_signal(stop);
    if let Some(body) = body {
        init.set_body(&JsValue::from_str(&body.to_string()));
    }
    match JsFuture::from(window.fetch_with_str_and_init(path, &init)).await {
        Ok(response) => Ok(response.unchecked_into()),
        Err(_) => Err(format!("Nothing answers at {}. Is dry on there?", place())),
    }
}

impl Instances for Far {
    fn list(&self) -> Vec<Summary> {
        self.mirror.borrow().shown.iter().map(|shown| shown.instance.clone()).collect()
    }

    fn open(&self, id: &str) -> Option<Shown> {
        self.mirror.borrow().shown.iter().find(|shown| shown.instance.id == id).cloned()
    }

    /// Posted at once; what the server refuses comes later, in `status().notes`.
    fn act(&self, action: Action) -> Result<String, Problem> {
        let post = post_for(&action)?;
        if self.mirror.borrow().is_removed() {
            return Err(Problem::new(Code::NotPaired, "This page was removed on the computer: pair it again."));
        }
        let (token, mirror, app) = (self.kept.token.clone(), Rc::clone(&self.mirror), self.app.clone());
        spawn_local(async move {
            let done = match asked("POST", &post.path, Some(&token), Some(&post.body)).await {
                Ok(reply) => answered(&reply),
                Err(why) => Err(not_sent(&why)),
            };
            if let Err(problem) = done {
                changed(&mirror, &app, |mirror| mirror.refused(problem));
            }
        });
        Ok("Sent.".to_string())
    }

    fn version(&self) -> u64 {
        self.mirror.borrow().version
    }

    fn growing(&self) -> BTreeMap<String, Growing> {
        self.mirror.borrow().shown.iter().filter_map(|shown| Some((shown.instance.id.clone(), shown.growing.clone()?))).collect()
    }

    fn status(&self) -> Status {
        let mirror = self.mirror.borrow();
        Status { link: mirror.link.clone(), notes: mirror.notes.clone() }
    }
}

impl Steered for Far {
    fn may_start(&self) -> bool {
        self.mirror.borrow().may_start
    }

    fn pictures_of(&self, id: &str) -> Option<Place> {
        Some(Place { id: id.to_string(), at: At::There(self.kept.token.clone()) })
    }

    fn start(&self, engine: &str, model: Option<&str>, words: Option<&str>, begin: &Begin) -> Result<String, String> {
        if model.is_some() {
            return Err("The computer picks the model its instances ask: start it without naming one.".to_string());
        }
        self.act(Action::Start { engine: engine.to_string(), words: words.map(str::to_string), begin: begin.clone() }).map_err(|problem| problem.error)
    }
}
