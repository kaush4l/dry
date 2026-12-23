//! Running, in a browser page: the page's side of the instances, step for
//! step what `hosting/jobs.rs` is for a host on a computer. After every
//! reload it asks `instances::jobs` what to start, does each new job with
//! the `InPage` worker while the page goes on, and when one ends it gives
//! what came back to `instances::heard`, which writes the run; then the
//! store is saved and the page reloads. There is no timer: a step that ends
//! is what makes the next one start. A job whose run now wants something
//! else is stopped, as on the desktop: its model call is cut off, and the
//! connection closed.
//!
//! | step                    | a host on a computer (`hosting/jobs.rs`)       | browser page (here) |
//! |-------------------------|------------------------------------------------|---------------------|
//! | at the start            | the host takes the state's lock, reopens the runs | `begin`: reopen the runs |
//! | the state was read      | `keep_going`: `jobs(wholes, busy)`             | `keep_going`: `jobs(wholes, busy)`, the same |
//! | do one job              | `Worker::work` on a thread of its own (it blocks) | `InPage::work`, awaited on the page's own thread (`fetch` does not block) |
//! | it came back            | `came_back`: `heard`, not busy; the host looks again and tells its subscribers | `came_back`: `heard`, not busy, save the store (a page's store is in memory until saved), `reload` |
//! | it all ends             | stop every job still running, and start none   | nothing: a page that closes closes its connections |
//!
//! Two tabs of the page on one site each run every instance: the browser's
//! lock between tabs (Web Locks) is not yet a stable part of the web-sys
//! crate, so it is not taken here.
//!
//! Only `web::start` calls `begin`, once the app runs; the browser's tests
//! never do, so for them `keep_going` does nothing.

use std::rc::Rc;

use dry_core::engine::{Heard, Want};
use gpui::{App, Global};
use web_sys::AbortController;

use super::{said, save_in_line};
use super::worker::InPage;
use crate::instances::{Whole, growing, heard, jobs, reopen_all};
use crate::store::Saved;
use crate::{StateSource, reload, report};

/// The jobs being done while the page goes on, and who does them. Set once,
/// by `begin`.
// (`Global`: GPUI keeps one value of this type for the whole app; code
// holding the app (`cx`) reads it with `cx.try_global`.)
pub struct Background {
    // (`Rc`: one worker, shared by every job at once, on the page's one thread.)
    pub worker: Rc<InPage>,
    /// The page's store, to take back what came; the worker uses the same one.
    pub store: Rc<Saved>,
    pub busy: Vec<Busy>,
}

impl Global for Background {}

/// One job being done: for which instance, what its run wanted when it
/// began, and what stops it.
#[derive(Clone, Debug)]
pub struct Busy {
    pub id: String,
    pub waits_for: Want,
    /// The browser's own stop, made for one job: `abort` cuts its `fetch` off.
    // (A clone is the same controller, as every JavaScript object is shared.)
    pub stop: AbortController,
}

/// Start running instances: close the calls a reload of the page cut off
/// (once per start, before any step), then do what every run waits for.
pub fn begin(cx: &mut App) {
    let Some(StateSource::Kept(store)) = cx.try_global::<StateSource>() else { return };
    let store = Rc::clone(store);
    if let Err(problem) = reopen_all(store.as_ref()) {
        report(&format!("instances not reopened: {problem}"));
    }
    let worker = Rc::new(InPage { store: Rc::clone(&store) });
    cx.set_global(Background { worker, store, busy: Vec::new() });
    save_in_line(cx);
    if let Err(problem) = reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
}

/// Start and stop jobs, as `jobs` decides from the instances just read. Does
/// nothing until `begin` was called.
pub fn keep_going(cx: &mut App, wholes: &[Whole]) {
    let Some(background) = cx.try_global::<Background>() else { return };
    let busy: Vec<(String, Want)> = background.busy.iter().map(|busy| (busy.id.clone(), busy.waits_for.clone())).collect();
    let to_do = jobs(wholes, &busy);
    // The job stays busy until it comes back, in a moment, so one instance
    // never has two jobs at once.
    for busy in background.busy.iter().filter(|busy| to_do.stop.contains(&busy.id)) {
        busy.stop.abort();
    }
    let worker = Rc::clone(&background.worker);
    for job in to_do.start {
        // (Every browser that runs this page has `AbortController`.)
        let stop = match AbortController::new() {
            Ok(stop) => stop,
            Err(problem) => {
                report(&said(&format!("{}: its next step could not be started", job.id), &problem));
                continue;
            }
        };
        let busy = Busy { id: job.id.clone(), waits_for: job.waits_for.clone(), stop };
        cx.global_mut::<Background>().busy.push(busy.clone());
        let worker = Rc::clone(&worker);
        // (`async move`: the task takes `worker`, `job` and `busy` with it.
        // It runs on the page's own thread; while it waits for the model
        // server, the page goes on.)
        cx.spawn(async move |cx| {
            let came = worker.work(&job, &busy.stop.signal()).await;
            cx.update(|cx| came_back(cx, &busy, came));
        })
        .detach();
    }
}

/// A job came back: the run hears it (or drops it, when it no longer waits
/// for it), the job is no longer busy, the store is saved, and the page
/// shows what changed, which starts the next step.
fn came_back(cx: &mut App, busy: &Busy, came: Result<Heard, String>) {
    // Whole, cut off or failed: the answer grows no more.
    growing::forget(&busy.id);
    let Some(background) = cx.try_global::<Background>() else { return };
    let store = Rc::clone(&background.store);
    // A call that was stopped has nothing to say, and is no failure: what the
    // run wants now is done afresh (as `cut_off` in `hosting/jobs.rs`).
    let cut_off = busy.stop.signal().aborted() && came.is_err();
    if !cut_off && let Err(problem) = heard(store.as_ref(), &busy.id, &busy.waits_for, came) {
        report(&format!("{}: what came back was not kept: {problem}", busy.id));
    }
    cx.global_mut::<Background>().busy.retain(|one| one.id != busy.id);
    save_in_line(cx);
    if let Err(problem) = reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
}
