//! The page's kernels, asked of the page: every Linux machine it runs now,
//! a session's or an instance's, with what each uses, so the server page
//! and the dashboard list them and a person sees what they cost.
//!
//! ```text
//!   reload, on a page that lists them ──► keep_looking ──► every 5 s, while it is shown:
//!                                                       dryKernel.kernels() ──► read ──► the same as known?
//!                                                             │ no                          │ yes: nothing is done
//!                                                             ▼
//!   a kernel was made or freed ──► look ──────────────► keep ──► reload ──► the page shows them
//!
//!   stop_kernel { id } ──► stop ──► dryKernel.stop(id), and forgotten here at once
//! ```
//!
//! Every 5 seconds, and only while a page that lists them is shown. Memory
//! moves slowly and is read at a glance, so a fresher number tells a
//! person nothing more. Each look costs something: one small program
//! (`cat /proc/meminfo`) run inside every kernel, and a reload of the page
//! when a number changed. At this pace that is a few thousandths of a
//! second of work in each five. On any other page nothing is asked at
//! all, and with no kernel made the page answers without fetching one.
//!
//! What is known is kept here for the page's one thread, as the growing
//! answers are kept (`instances/growing.rs`): `sessions::shown` reads it
//! through `host::kernels` each time the state is read.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use gpui::App;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::Promise;

use super::said;
use super::sessions::{self, Sessions, stop_in_page};
use crate::sessions::kernels::{Kernel, read};
use crate::{reload, report, view};

/// How often the page is asked, while a page that lists them is shown.
const EVERY: Duration = Duration::from_secs(5);

/// The page that shows the sessions' terminals, and lists the kernels.
const SESSIONS: &str = crate::running::SESSIONS_PAGE;

/// The pages that list the kernels: the only ones that ask for them.
const LIST_THEM: [&str; 2] = [SESSIONS, crate::pages::OPENING];

#[wasm_bindgen]
extern "C" {
    /// Every kernel the page runs, as JSON text (`sessions/kernels.rs`).
    #[wasm_bindgen(js_namespace = dryKernel, js_name = kernels, catch)]
    fn kernels_of_the_page() -> Result<Promise, JsValue>;
}

thread_local! {
    /// The kernels, as the page last listed them.
    // (`thread_local`: one value for the page's thread, which is the only one.)
    static KNOWN: RefCell<Vec<Kernel>> = const { RefCell::new(Vec::new()) };
    /// Whether the look every few seconds goes on, so there is never a second.
    static LOOKING: Cell<bool> = const { Cell::new(false) };
}

/// The kernels the page runs, as it last listed them.
pub fn known() -> Vec<Kernel> {
    KNOWN.with(|known| known.borrow().clone())
}

/// Keep what the page listed. True when it is another list than before.
pub fn keep(listed: Vec<Kernel>) -> bool {
    KNOWN.with(|known| {
        let other = *known.borrow() != listed;
        *known.borrow_mut() = listed;
        other
    })
}

/// The kernel `id` is being stopped: it is listed no more, from now on.
pub fn forget(id: &str) {
    KNOWN.with(|known| known.borrow_mut().retain(|kernel| kernel.id != id));
}

/// Ask the page which kernels it runs, and what each uses.
pub async fn ask() -> Result<Vec<Kernel>, String> {
    let asked = kernels_of_the_page().map_err(|problem| said("the page's Linux machines could not be asked for", &problem))?;
    let listed = JsFuture::from(asked).await.map_err(|problem| said("the page's Linux machines could not be listed", &problem))?;
    read(&listed.as_string().unwrap_or_default())
}

/// Stop the kernel `id`, one the page listed: what the `stop_kernel` tool
/// does for a kernel that belongs to no session that runs. Its instance's
/// next command boots a new one, and puts its kept files back in it.
pub fn stop(id: &str) -> Result<String, String> {
    if !known().iter().any(|kernel| kernel.id == id) {
        return Err(format!("{id}: no Linux machine by that id runs in this page"));
    }
    // (The promise is let go: the page stops it by itself, and the next
    // look says whether it is gone.)
    let _stopping = stop_in_page(id).map_err(|problem| said(&format!("{id}: its Linux machine could not be stopped"), &problem))?;
    forget(id);
    Ok(format!("{id}: its Linux machine is stopped. Its next command starts a new one"))
}

/// Delete the disk `disk`, which the kernel of `id` kept its changes on:
/// what the `delete_machine_disk` tool does in a page. Asked, and not
/// waited for: a refusal is told when it comes.
pub fn forget_disk(id: &str, disk: &str) -> Result<(), String> {
    sessions::forget_disk(id, disk).map_err(|problem| said("its disk could not be deleted", &problem))
}

/// Whether the page shown is one of these.
fn is_shown(pages: &[&str], cx: &App) -> bool {
    cx.try_global::<view::CurrentSource>().is_some_and(|source| pages.contains(&&*source.0.name))
}

/// Whether the page shown is the server page, which shows the sessions'
/// terminals.
pub fn sessions_page_is_shown(cx: &App) -> bool {
    is_shown(&[SESSIONS], cx)
}

/// Ask once, now, and show what changed: a kernel was made or freed. Does
/// nothing on another page, where nothing lists them.
pub fn look(cx: &mut App) {
    if !is_shown(&LIST_THEM, cx) {
        return;
    }
    cx.spawn(async move |cx| {
        let listed = ask().await;
        cx.update(|cx| heard(cx, listed));
    })
    .detach();
}

/// Keep asking while a page that lists them is shown: called at every reload,
/// and does nothing until the sessions were begun (`sessions::begin`), nor
/// while the asking goes on already. It ends by itself when another page
/// is shown, and a reload on one that lists them starts it again.
pub fn keep_looking(cx: &mut App) {
    if !cx.has_global::<Sessions>() || !is_shown(&LIST_THEM, cx) || LOOKING.replace(true) {
        return;
    }
    // (`cx.spawn`: a task on the page's own thread; the wait between two
    // looks holds nothing up. `detach`: it runs on by itself.)
    cx.spawn(async move |cx| {
        while cx.update(|cx| is_shown(&LIST_THEM, cx)) {
            let listed = ask().await;
            cx.update(|cx| heard(cx, listed));
            cx.background_executor().timer(EVERY).await;
        }
        LOOKING.set(false);
    })
    .detach();
}

/// What the page listed is kept, and shown when it is another list than
/// before. A page that could not be asked keeps what was known.
fn heard(cx: &mut App, listed: Result<Vec<Kernel>, String>) {
    match listed {
        Ok(listed) => {
            if keep(listed)
                && let Err(problem) = reload(cx)
            {
                report(&format!("state not read again: {problem}"));
            }
        }
        Err(problem) => report(&problem),
    }
}
