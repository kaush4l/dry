//! The kernel's tools, in a browser page: an instance's commands run in a
//! Linux kernel of its own (unkernel: Linux compiled to wasm), inside the
//! page. Nothing is started until a tool is called:
//!
//! ```text
//!   the model calls run-command { "command": "wc -l notes.txt" }
//!        │  worker.rs: a kernel's tool, so it comes here
//!        ▼
//!   dryKernel.run(id, files, name, given)        (index.html)
//!        │  the first call fetches unkernel/tools.js and the kernel itself;
//!        │  the first call for this instance boots its kernel
//!        ▼
//!   the instance's kept files are put in /work, the tool runs there,
//!   and /work's files come back with what the tool said
//! ```
//!
//! The kernel is part of the app, as the database is: there is no service
//! beside it. It lives in the page's memory, so a reload ends it; the files
//! do not end with it, because they are kept in the store after every call
//! and put back before the next.
//!
//! What a command can reach: its own kernel, and nothing else. Not the
//! page, not this machine's files, not the network. So nobody is asked
//! before one runs, unlike a command on a computer.
//!
//! What the model is shown of the two tools is not written here: their
//! cards come from the core's tool table, for the embedded mode
//! (`dry_core::engine::declaration`, through `host::offered`). This file
//! only does them. The page's side answers a whole call at a time, and is
//! awaited; it does not yet answer the core's `Ask`, one at a time.

use dry_core::engine::declaration::{LIST_FILES, RUN_COMMAND};
use dry_core::engine::{Call, Heard, MemoryFolder};
use serde::Deserialize;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::Promise;
use web_sys::AbortSignal;

// (`extern "C"` with `wasm_bindgen`: a JavaScript function, called from
// Rust. `catch`: what it throws comes back as an `Err`, as when the page
// has no `dryKernel` at all.)
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = dryKernel, js_name = run, catch)]
    fn run_in_kernel(id: &str, files: &str, name: &str, given: &str, stop: &AbortSignal) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = act, catch)]
    fn act_in_kernel(id: &str, what: &str, given: &str) -> Result<Promise, JsValue>;
}

/// Do one piece of the chat's work in the machine of the session `id`
/// (`act` in `unkernel/tools.js`), and give the page's own JSON.
pub async fn act(id: &str, what: &str, given: &str) -> Result<String, String> {
    let promise = act_in_kernel(id, what, given).map_err(|problem| words_of(&problem))?;
    let answer = JsFuture::from(promise).await.map_err(|problem| words_of(&problem))?;
    answer.as_string().ok_or_else(|| "its Linux machine gave back no text".to_string())
}

/// Whether a tool by this name is one the kernel does: the two of the
/// tool table that need a machine, not only files.
pub fn does(name: &str) -> bool {
    name == LIST_FILES.name || name == RUN_COMMAND.name
}

/// What the page's side gives back.
#[derive(Deserialize)]
struct Came {
    words: String,
    failed: bool,
    /// The work folder's text files, as the tool left them.
    files: MemoryFolder,
}

/// Do one of the kernel's tools for the instance `id`, whose kept files are
/// `files`: what the model is told, and the files as the tool left them.
/// `Err` when the kernel could not be reached at all; the caller tells the
/// model so, and keeps the files as they were.
pub async fn run(id: &str, files: &MemoryFolder, call: &Call, stop: &AbortSignal) -> Result<(Heard, MemoryFolder), String> {
    let said = |problem: JsValue| format!("{}: the Linux machine could not be used: {}", call.name, words_of(&problem));
    let kept = serde_json::to_string(&files.files).map_err(|problem| format!("{id}: its files could not be written as JSON: {problem}"))?;
    let promise = run_in_kernel(id, &kept, &call.name, &call.with.to_string(), stop).map_err(said)?;
    let answer = JsFuture::from(promise).await.map_err(said)?;
    let text = answer.as_string().ok_or_else(|| format!("{}: the Linux machine gave back no text", call.name))?;
    let came: Came = serde_json::from_str(&text).map_err(|problem| format!("{}: what the Linux machine gave back could not be read: {problem}", call.name))?;
    Ok((Heard::CameBack { words: came.words, failed: came.failed }, came.files))
}

/// A JavaScript error as words: its message, or itself as text.
fn words_of(problem: &JsValue) -> String {
    let message = wasm_bindgen_futures::js_sys::Reflect::get(problem, &JsValue::from_str("message")).ok().and_then(|message| message.as_string());
    message.or_else(|| problem.as_string()).unwrap_or_else(|| format!("{problem:?}"))
}
