//! The browser's own part of the app: its start, where its state is kept,
//! and the one function the page gets, `dry.call`. A browser gives a page
//! no folder, so the state is one redb database kept whole as one file,
//! `state.redb`, in the browser's storage for this site (OPFS). It is read
//! once at the start; after each change its bytes are written.
//!
//! In run order: the page's loader fetches the `.wasm`, then calls `start`:
//! it opens `state.redb`, starts the app with that store (`run`, as on the
//! desktop), starts running the instances kept there (`running`), and gives
//! the page a `Dry`, kept as `window.dry`. Each `dry.call` runs a tool on
//! the store, shows the change, and saves it; each instance step that comes
//! back is saved the same way, in the same line.
//!
//! The instances' parts, each the browser's own of a desktop part:
//!
//! | file                | does                                             | on the desktop |
//! |---------------------|--------------------------------------------------|----------------|
//! | `sealed_in_page.rs` | runs the carried instance file, for every step  | `dry_agent::Sealed` (`crates/agent/src/sealed.rs`) |
//! | `fetch.rs`          | sends a request to the model server             | `dry_agent::Http` |
//! | `worker.rs`         | does one job: the model, or a file tool          | `instances/worker.rs` |
//! | `running.rs`        | starts jobs after a reload, takes what came back | `hosting/jobs.rs` |
//!
//! And the sessions' parts:
//!
//! | file          | does                                                   | on the desktop |
//! |---------------|--------------------------------------------------------|----------------|
//! | `sessions.rs` | opens, feeds and stops each session's terminal, a shell in a kernel of its own | `sessions/running.rs`, `sessions/pump.rs` |
//! | `kernels.rs`  | asks the page which kernels run, and what each uses    | – (a computer has none) |
//!
//! `mac_keys.rs` gives a browser on a Mac the Mac's own editing keys.
//!
//! `canvas.rs` reads what the page's canvas shows, for a picture of the app; on a Mac GPUI reads the window itself.

pub mod mac_keys;
// A test only: the app started in the test's page, and every page drawn.
#[cfg(test)]
mod drawn;
#[cfg(test)]
mod voice_tests;
#[cfg(test)]
mod permissions_tests;
#[cfg(test)]
mod phone_tests;
pub mod battery;
pub mod canvas;
pub mod connect;
mod fetch;
pub use fetch::picture;
pub mod kernel;
pub mod kernels;
pub mod lent;
pub mod listener;
pub mod microphone;
mod opfs;
pub mod permissions;
pub mod picked;
pub mod preview;
pub mod running;
pub mod sealed_in_page;
pub mod sessions;
pub mod speaker;
pub mod worker;

use std::rc::Rc;

use dry_core::ui::Call;
use gpui::{App, AsyncApp, Global, Window};
use serde_json::Value;
use wasm_bindgen::convert::TryFromJsValue;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::js_sys::Promise;
use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
use web_sys::console;

use crate::components::Typed;
use crate::store::{Restore, Saved, Database, restore};
use crate::{StateSource, picks_page, refused, reload, run, sent, state, tools, view};

/// The file the app's state is kept in.
pub const STATE_FILE: &str = "state.redb";

/// What a `dry.call` adds to its answer when nothing is saved this visit.
const NOT_KEPT: &str = "not kept: nothing is saved this visit (the console says why)";

/// The page's way in, called once the `.wasm` has loaded: opens the state,
/// starts the app on it, and gives the page what `dry.call` goes through,
/// once the app runs. `page` is the page to show; left out, the dashboard,
/// whichever page was open when the app was last closed, and the chat while
/// none is picked to think.
#[wasm_bindgen]
pub async fn start(page: Option<String>) -> Result<Dry, JsValue> {
    // Panics and logs go to the browser's console.
    gpui_platform::web_init();
    ask_to_keep_storage();
    let opened = open_state(STATE_FILE).await;
    // The chats' database, shared by every tab: read before anything asks
    // for an agent. What cannot be kept says so on the chat page.
    if let Err(problem) = chat::prepare(connect::token(&opened.store).as_deref()).await {
        console::warn_1(&JsValue::from_str(&problem));
    }
    if let Err(problem) = crate::models::carry::over(&opened.store) {
        console::warn_1(&JsValue::from_str(&problem));
    }
    for note in &opened.notes {
        console::warn_1(&JsValue::from_str(note));
    }
    // GPUI starts the app later, once the GPU is set up, and calls
    // `on_ready` then: this promise carries the `Dry` made there back here.
    let ready = Promise::with_resolvers::<JsValue, JsValue>();
    let resolve = ready.resolve();
    let keep = opened.keep;
    // Someone new has no model, and the chat is where one is added first.
    let page = page.or_else(|| crate::models::is_new_here(&opened.store).then(|| "chat".to_owned()));
    let page = page.as_deref().map(|name| state::ui(&opened.store, &mut Vec::new()).page(name).cloned()).transpose().map_err(|problem| JsValue::from_str(&problem))?;
    // With no page asked for, the page left open last time is forgotten:
    // the app opens on the dashboard at every start (`pages.rs`).
    if page.is_none()
        && let Err(problem) = crate::pages::forget_remembered(&opened.store)
    {
        console::warn_1(&JsValue::from_str(&format!("the page left open last time still opens: {problem}")));
    }
    run(StateSource::Kept(Rc::new(opened.store)), page, move |cx: &mut App| {
        cx.set_global(Calls { keep, last: Promise::resolve(&JsValue::UNDEFINED) });
        // The sessions first: what a reload of the page left "running" is
        // written as closed before the reload below starts anything.
        sessions::begin(cx);
        running::begin(cx);
        connect::begin(cx);
        crate::voice::begin(cx);
        lent::begin(cx);
        hear_the_other_tabs(cx);
        crate::quests::hear(cx);
        let dry = Dry { app: cx.to_async() };
        if let Err(problem) = resolve.call1(&JsValue::UNDEFINED, &JsValue::from(dry)) {
            console::error_2(&JsValue::from_str("the page was not given dry:"), &problem);
        }
    });
    let dry = JsFuture::from(ready.promise()).await?;
    Dry::try_from_js_value(dry)
}

/// Another tab wrote to the chats' database: whoever shows an agent reads
/// it again, a moment later, once nothing else is running.
fn hear_the_other_tabs(cx: &App) {
    let app = cx.to_async();
    engine::store::sqlite::shared::when_changed(move || {
        let app = app.clone();
        spawn_local(async move { app.update(|cx| cx.set_global(crate::chat::ink::Changed)) });
    });
}

/// Ask before the page is closed or loaded again, while something would be
/// lost: an agent works, a file is not saved. The browser has its own words
/// for the question.
pub fn warn_before_leaving(would_lose: bool) {
    let Some(window) = web_sys::window() else { return };
    // (`once_into_js` frees itself only when called: so one function is made
    // for the page's life, and set or taken away.)
    thread_local! {
        static ASK: Closure<dyn FnMut(web_sys::Event)> = Closure::new(|event: web_sys::Event| event.prevent_default());
    }
    ASK.with(|ask| window.set_onbeforeunload(would_lose.then(|| ask.as_ref().unchecked_ref())));
}

/// Asks the browser to keep this site's storage when the disk runs short.
/// The answer is not waited for: Chrome and Safari decide by themselves,
/// Firefox asks the user.
fn ask_to_keep_storage() {
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Err(problem) = window.navigator().storage().persist() {
        console::warn_2(&JsValue::from_str("the browser was not asked to keep storage:"), &problem);
    }
}

/// What the page holds once the app runs, as `window.dry`.
#[wasm_bindgen]
pub struct Dry {
    /// The running app, reached from outside GPUI's own calls.
    app: AsyncApp,
}

/// The calls made, by the page or by a press: one line for both.
struct Calls {
    /// Whether changes are saved to `state.redb` (`Opened::keep`).
    keep: bool,
    /// The last call's promise. Each call waits for it, so calls run, and
    /// saves are written, one at a time in the order they came: the newest
    /// bytes are written last.
    last: Promise,
}

impl Global for Calls {}

#[wasm_bindgen]
impl Dry {
    /// Calls one tool with its arguments as JSON text, as `--call` does on
    /// the desktop, and shows the change. The promise gives the tool's text
    /// once the change is saved in `state.redb`; it fails with the tool's
    /// refusal, or with why the save failed.
    pub fn call(&self, tool: &str, arguments: &str) -> Promise {
        let arguments = match serde_json::from_str(arguments) {
            Ok(arguments) => arguments,
            Err(e) => return Promise::reject(&JsValue::from_str(&format!("{tool}: the arguments are not JSON: {e}"))),
        };
        self.app.update(|cx| match crate::follow::pressed_there(tool, &arguments, cx) {
            // (Another computer's to do, whose missions are shown: `phone.js` opens one of them.)
            Some(Ok(())) => Promise::resolve(&JsValue::from_str("asked of the computer that works on it")),
            Some(Err(why)) => Promise::reject(&JsValue::from_str(&why)),
            None => queue(tool, arguments, cx),
        })
    }

    /// Types `text` into the terminal of the session `id`, as its keyboard
    /// would: `dry.type("shell-1", "ls\r")` (`\r` is the Enter key). True
    /// when it was taken: false for a session whose terminal is not open,
    /// or has ended. For trying a session from the browser's console,
    /// where no key can be pressed by a script; what its screen shows then
    /// is read with `dry.call("read_session", '{"id":"shell-1"}')`. Only in
    /// a page: there the shell is in a machine that reaches nothing
    /// outside itself, so typing into it from a script can harm nothing.
    #[wasm_bindgen(js_name = "type")]
    pub fn type_into(&self, id: &str, text: &str) -> bool {
        crate::terminals::send(id, text.as_bytes())
    }
}

/// A function that a script beside the app put on the page (`phone.js`).
pub fn of_the_page(name: &str) -> Option<wasm_bindgen_futures::js_sys::Function> {
    use wasm_bindgen::JsCast as _;
    wasm_bindgen_futures::js_sys::Reflect::get(web_sys::window()?.as_ref(), &JsValue::from_str(name)).ok()?.dyn_into().ok()
}

/// A press's call. Its answer comes later, so this asks for the window again
/// then: to empty what was typed when it was taken, or to say why not.
pub fn press(call: Call, kept: Typed, back: bool, arguments: Value, window: &Window, cx: &mut App) {
    let answer = queue(&call.tool, arguments, cx);
    let (window, app) = (window.window_handle(), cx.to_async());
    spawn_local(async move {
        let answer = JsFuture::from(answer).await;
        // The window is gone only when the page is.
        let _ = app.update(|cx| {
            window.update(cx, |_, window, cx| match answer {
                Ok(_) => sent(&call, &kept, window, cx),
                Err(why) => refused(&why.as_string().unwrap_or_else(|| format!("{why:?}")), &call, &kept, back, window, cx),
            })
        });
    });
}

/// Puts a call last in the line. Its promise gives what the tool says.
fn queue(tool: &str, arguments: Value, cx: &mut App) -> Promise {
    let app = cx.to_async();
    let calls = cx.global_mut::<Calls>();
    let call = future_to_promise(call_after(calls.last.clone(), app, calls.keep, tool.to_owned(), arguments));
    calls.last = call.clone();
    call
}

/// Waits for the call before, whatever it gave, then makes this one.
async fn call_after(before: Promise, app: AsyncApp, keep: bool, tool: String, arguments: Value) -> Result<JsValue, JsValue> {
    let _ = JsFuture::from(before).await;
    match call_one(&app, keep, &tool, arguments).await {
        Ok(said) => Ok(JsValue::from_str(&said)),
        Err(why) => Err(JsValue::from_str(&why)),
    }
}

/// One call: change the state and show it, then save it.
async fn call_one(app: &AsyncApp, keep: bool, tool: &str, arguments: Value) -> Result<String, String> {
    let (said, store) = app.update(|cx| change(cx, tool, arguments))?;
    if !keep {
        return Ok(format!("{said}\n{NOT_KEPT}"));
    }
    if let Err(why) = save(&store, STATE_FILE).await {
        let not_kept = format!("not kept: {why}");
        console::error_1(&JsValue::from_str(&format!("{tool}: {not_kept}")));
        return Err(not_kept);
    }
    Ok(said)
}

/// Runs the tool on the kept store and shows what it changed. Gives the
/// tool's text, and the store for the caller to save.
fn change(cx: &mut App, tool: &str, arguments: Value) -> Result<(String, Rc<Saved>), String> {
    let StateSource::Kept(store) = cx.try_global::<StateSource>().ok_or("the app runs with no state")?;
    let store = store.clone();
    let picks = picks_page(tool, &arguments);
    let said = crate::with_steered(cx, store.as_ref(), |steered| tools::call_on(store.as_ref(), steered, tool, arguments))?;
    if picks {
        cx.set_global(view::Asked(None));
    }
    if let Err(problem) = reload(cx) {
        console::warn_1(&JsValue::from_str(&format!("the change is not shown: {problem}")));
    }
    Ok((said, store))
}

/// Saves the store after a change no call made (an instance's step came
/// back), in the same line as the calls, so the newest bytes are still
/// written last. Nothing is saved this visit when `Calls::keep` says so.
pub fn save_in_line(cx: &mut App) {
    let Some(StateSource::Kept(store)) = cx.try_global::<StateSource>() else { return };
    let store = store.clone();
    let Some(calls) = cx.try_global::<Calls>() else { return };
    if !calls.keep {
        return;
    }
    let saving = future_to_promise(save_after(calls.last.clone(), store));
    cx.global_mut::<Calls>().last = saving;
}

/// Waits until what was saved last is written: `false` when nothing is kept this visit.
pub async fn is_saved(app: &AsyncApp) -> bool {
    let last = app.update(|cx| cx.try_global::<Calls>().filter(|calls| calls.keep).map(|calls| calls.last.clone()));
    match last {
        Some(last) => JsFuture::from(last).await.is_ok(),
        None => false,
    }
}

/// Waits for the call or save before, whatever it gave, then saves.
async fn save_after(before: Promise, store: Rc<Saved>) -> Result<JsValue, JsValue> {
    let _ = JsFuture::from(before).await;
    if let Err(why) = save(&store, STATE_FILE).await {
        console::error_1(&JsValue::from_str(&format!("an instance's step: not kept: {why}")));
    }
    Ok(JsValue::UNDEFINED)
}

/// Writes the store's bytes as `file` when anything changed since they were
/// last taken. A failed write marks them again, so the next save tries
/// again: a later call never says done while the file lacks a change.
async fn save(store: &Saved, file: &str) -> Result<(), String> {
    let Some(bytes) = store.take_unsaved()? else {
        return Ok(());
    };
    if let Err(why) = opfs::write(file, &bytes).await {
        store.mark_unsaved();
        return Err(why);
    }
    console::log_1(&JsValue::from_str(&format!("{file} saved: {} bytes", bytes.len())));
    Ok(())
}

/// The state a start opened, and how to treat it.
pub struct Opened {
    /// The documents, in memory.
    pub store: Saved,
    /// Whether changes are written back to the file. `false` when the
    /// storage could not be reached, or when a broken file could not be
    /// copied aside, since writing would then lose it.
    pub keep: bool,
    /// What went wrong, one line each, for the page to show.
    pub notes: Vec<String>,
}

/// Opens the state kept in `file`. It never fails: whatever happens, the app
/// gets a store and runs, on its defaults when nothing could be read.
pub async fn open_state(file: &str) -> Opened {
    match restore(opfs::read(file).await) {
        Restore::Fresh => Opened { store: fresh(), keep: true, notes: Vec::new() },
        Restore::Restored(database) => Opened { store: Saved::new(database), keep: true, notes: Vec::new() },
        Restore::Unreadable { bytes, problem } => set_aside(file, &bytes, &problem).await,
        Restore::Unreachable(problem) => Opened {
            store: fresh(),
            keep: false,
            notes: vec![format!("{file} could not be reached, so nothing is kept this visit: {problem}")],
        },
    }
}

/// A file that is not a database is copied to `{file}.unreadable` before
/// anything can write over it. The new state is kept only if the copy was
/// made, so the old file is never lost.
async fn set_aside(file: &str, bytes: &[u8], problem: &str) -> Opened {
    let copy = format!("{file}.unreadable");
    match opfs::write(&copy, bytes).await {
        Ok(()) => Opened {
            store: fresh(),
            keep: true,
            notes: vec![format!("{file} is not a database ({problem}); it was copied to {copy}, and the app starts from its defaults")],
        },
        Err(why) => Opened {
            store: fresh(),
            keep: false,
            notes: vec![format!("{file} is not a database ({problem}) and could not be copied aside ({why}), so nothing is kept this visit")],
        },
    }
}

/// An empty store: the app's defaults, nothing chosen yet.
fn fresh() -> Saved {
    Saved::new(Database::in_memory())
}

/// Whether this browser keeps a document in `file` of its storage: written
/// as the app writes its own state, and read by a state opened anew, as
/// after a reload (`targets.rs`).
#[cfg(test)]
pub async fn keeps_a_document(file: &str) -> Result<(), String> {
    let opened = open_state(file).await;
    if !opened.keep {
        return Err(opened.notes.join(" "));
    }
    crate::targets::keep(&opened.store)?;
    save(&opened.store, file).await?;
    crate::targets::is_kept(&open_state(file).await.store)
}

// Tests in a real browser (headless Chrome, `cargo test-browser`). All share
// the test page's storage, so each uses a file name of its own.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;
    use serde_json::{Value, json};
    use wasm_bindgen_futures::js_sys::{Object, Reflect, global};
    use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

    wasm_bindgen_test_configure!(run_in_browser);

    #[wasm_bindgen_test]
    async fn bytes_written_read_back() {
        opfs::write("t-bytes", &[1, 2, 3]).await.unwrap();
        assert_eq!(opfs::read("t-bytes").await.unwrap(), Some(vec![1, 2, 3]));
    }

    #[wasm_bindgen_test]
    async fn a_missing_file_is_nothing_not_a_failure() {
        assert_eq!(opfs::read("t-never").await.unwrap(), None);
    }

    #[wasm_bindgen_test]
    async fn a_file_that_is_not_a_database_is_set_aside_and_kept() {
        opfs::write("t-junk.db", b"junk").await.unwrap();
        let opened = open_state("t-junk.db").await;
        assert!(opened.keep && opened.store.read("preferences").is_none() && !opened.notes.is_empty());
        assert_eq!(opfs::read("t-junk.db.unreadable").await.unwrap(), Some(b"junk".to_vec()));
        assert_eq!(opfs::read("t-junk.db").await.unwrap(), Some(b"junk".to_vec()));
    }

    #[wasm_bindgen_test]
    async fn a_saved_change_is_there_when_opened_again() {
        let tree = json!({ "look": { "theme": "Cat" } });
        let opened = open_state("t-keep.db").await;
        opened.store.write("preferences", None, &tree, &Value::Null).unwrap();
        opfs::write("t-keep.db", &opened.store.take_unsaved().unwrap().unwrap()).await.unwrap();
        assert_eq!(open_state("t-keep.db").await.store.read("preferences").unwrap().tree, tree);
    }

    #[wasm_bindgen_test]
    async fn a_page_without_storage_starts_on_defaults_and_keeps_nothing() {
        // A page on plain http to another machine's address has no
        // `navigator.storage`. It is hidden here, and put back after.
        let navigator: Object = web_sys::window().unwrap().navigator().unchecked_into();
        let hidden = Object::new();
        Reflect::set(&hidden, &"value".into(), &JsValue::UNDEFINED).unwrap();
        Reflect::set(&hidden, &"configurable".into(), &JsValue::TRUE).unwrap();
        Object::define_property(&navigator, &"storage".into(), &hidden);
        let opened = open_state("t-nostorage.db").await;
        Reflect::delete_property(&navigator, &"storage".into()).unwrap();
        assert!(!opened.keep && opened.store.read("preferences").is_none() && !opened.notes.is_empty());
    }

    #[wasm_bindgen_test]
    async fn a_browser_that_cannot_write_files_says_so() {
        // Safari before 26 has no `createWritable`. It is hidden here, and
        // put back after.
        let class = Reflect::get(&global(), &"FileSystemFileHandle".into()).unwrap();
        let prototype: Object = Reflect::get(&class, &"prototype".into()).unwrap().unchecked_into();
        let writer = Reflect::get(&prototype, &"createWritable".into()).unwrap();
        Reflect::delete_property(&prototype, &"createWritable".into()).unwrap();
        let wrote = opfs::write("t-nowriter", &[1]).await;
        Reflect::set(&prototype, &"createWritable".into(), &writer).unwrap();
        assert!(wrote.is_err_and(|why| why.contains("cannot write")));
    }

    #[wasm_bindgen_test]
    async fn a_failed_save_is_tried_again_by_the_next_save() {
        let opened = open_state("t-retry.db").await;
        opened.store.write("preferences", None, &json!({ "look": { "theme": "Cat" } }), &Value::Null).unwrap();
        // The browser refuses a file name with "/", so this save fails.
        assert!(save(&opened.store, "t-retry/refused").await.is_err());
        save(&opened.store, "t-retry.db").await.unwrap();
        assert!(open_state("t-retry.db").await.store.read("preferences").is_some());
    }
}

/// A browser's error after what was being done, as one sentence.
pub(crate) fn said(doing: &str, problem: &JsValue) -> String {
    let words = problem.as_string().or_else(|| problem.dyn_ref::<wasm_bindgen_futures::js_sys::Error>().map(|error| String::from(error.message())));
    format!("{doing}: {}.", words.unwrap_or_else(|| format!("{problem:?}")))
}
