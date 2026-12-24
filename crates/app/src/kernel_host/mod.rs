//! The kernel host: the Mac app's own place for Linux machines. A browser
//! page runs them itself (unkernel: Linux compiled to wasm, which needs a
//! JavaScript engine). The Mac app has no such engine of its own, so it
//! keeps one hidden web view of the system's, which has what the kernel
//! needs with no flag set, and runs the same kernel with the same glue
//! (`unkernel/tools.js`) in it. A session in the embedded mode then gets a
//! Linux shell on a Mac as it does in a page, drawn by the same terminal
//! element from the same screens (`terminals.rs`).
//!
//! ```text
//!   the host's thread                       the main thread                         the page (hidden)
//!   sessions.rs: keep_up ── Call ──► tell ──► webview.rs: run the script ─────────► dryHost.open / type / resize / stop / ask
//!        ▲                                                                              │  unkernel/tools.js: one machine an id
//!        │ wake                              webview.rs: Messages ◄── JSON text ◄───────┘  opened, wrote, ended, answer
//!        └────── sessions.rs: heard ◄─────── heard (below)
//!                    │ terminals::feed ──► the screen ──► the window looks, and draws
//!   a terminal's own thread: a key was typed ──► step ── Call::Type ──► tell
//! ```
//!
//! | file          | its one job |
//! |---------------|-------------|
//! | `mod.rs`      | what the rest of the app calls, and the page as a plain interface (this file) |
//! | `calls.rs`    | the words between the app and the page, as text both ways |
//! | `sessions.rs` | the embedded sessions of a host: starts, stops and follows their terminals |
//! | `kernels.rs`  | what the page is asked, and the machines it runs, as the server page lists them |
//! | `reach.rs`    | where a machine may reach: the list of hosts, the ports, which addresses are public |
//! | `relay.rs`    | a machine's network, carried by the app: each lookup and connection decided, the bytes moved |
//! | `installs.rs` | `dry --check-installs`: a machine that fetches a package, is stopped, and still has it |
//! | `files.rs`    | where the kernel's files are, and how the page is given one |
//! | `page.html`   | the hidden page |
//! | `webview.rs`  | the web view itself, on the main thread |
//! | `check.rs`    | `dry --check-kernel`: one real machine, started and used, with no window |
//! | `speed.rs`    | `dry --check-kernel speed`: an agent's small job, timed there and on the computer itself |
//!
//! A window-side service that the host reaches through a plain interface.
//! The host (`hosting/`) names no toolkit and runs on a thread of its own;
//! a web view can only be used on the main thread, which is the window's.
//! So the host's side (`sessions.rs`) knows only `Page`: it tells a call
//! and comes back, never waiting, and what the page says arrives later as
//! `heard`. The real page hands each call to the main thread's queue
//! (`webview.rs`). That queue is served only where the program runs the
//! system's main loop, which a window does and `dry serve` does not: so a
//! window says it is there (`begin`), and without one a session in the
//! embedded mode is refused with a sentence (`NO_WINDOW`).
//!
//! Nothing is made at the start. The view is made the first time a
//! machine is asked for, and the kernel's code (about 14 MB) is fetched
//! by the page then; each machine boots at its own first use, in about
//! half a second on this Mac. When the last machine is stopped, the view
//! is let go of again, and its memory with it (`webview.rs`).
//!
//! A Mac's only, for now. An iPhone has the same web view, and nothing
//! here but the view's own bindings is a Mac's; it is not built there yet.

mod calls;
pub mod check;
mod files;
pub mod installs;
mod kernels;
pub mod reach;
pub mod relay;
pub mod sessions;
mod speed;
#[cfg(test)]
pub mod tests;
mod webview;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use calls::{Call, Said};
pub use kernels::known;

/// What a session's document says when it is asked for where no window
/// is: `dry serve` runs no main loop for a web view to live on.
pub const NO_WINDOW: &str = "Its Linux machine runs inside the app's window, and this host has none (dry serve): open the app to start it, or start a session on this computer instead.";

/// Whether a window runs in this program, and so the system's main loop.
static BEGUN: AtomicBool = AtomicBool::new(false);

/// A window says it is there: from now on a machine can be made in this
/// program. Called once by whoever runs the system's main loop, before a
/// host is started. Makes nothing.
pub fn begin() {
    BEGUN.store(true, Ordering::SeqCst);
}

/// The page the machines run in, as the host's side knows it: something
/// that is told a call, and says later what came of it (`heard`). The
/// app's is the hidden web view; a test's is a list.
pub trait Page: Send + Sync {
    /// Whether a machine can be made here, or the sentence that says why not.
    fn ready(&self) -> Result<(), String>;
    /// Have the page do `call`. Comes back at once, from any thread.
    fn tell(&self, call: Call);
}

/// The app's own hidden page.
struct InTheApp;

impl Page for InTheApp {
    fn ready(&self) -> Result<(), String> {
        if !BEGUN.load(Ordering::SeqCst) {
            return Err(NO_WINDOW.to_string());
        }
        files::folder().map(|_| ())
    }

    fn tell(&self, call: Call) {
        webview::tell(call);
    }
}

/// The app's own hidden page: one for the whole program.
pub fn in_the_app() -> Arc<dyn Page> {
    // (`OnceLock`: made the first time it is asked for, then shared.)
    static PAGE: OnceLock<Arc<dyn Page>> = OnceLock::new();
    Arc::clone(PAGE.get_or_init(|| Arc::new(InTheApp)))
}

/// `page` said something, or something happened to it: each goes to
/// whoever it is for. Called on the main thread by the web view.
pub fn heard(page: &Arc<dyn Page>, said: Said) {
    match said {
        Said::Answer { asked, came } => kernels::answered(asked, came),
        Said::Problem(problem) => say(&format!("the Linux machines' page: {problem}")),
        Said::Lost(why) => {
            say(&format!("the Linux machines are gone: {why}"));
            relay::the().lost(page);
            sessions::lost(page, &why);
            kernels::lost(page, &why);
        }
        // A guest wants something of the network: the relay decides.
        Said::Net(wanted) => relay::the().heard(page, wanted),
        said => sessions::heard(said),
    }
}

/// `page` was let go of because no machine ran in it any more: whatever
/// was still asked of it is answered, so nobody waits for a page that is
/// not there. No session is told: none had a machine there.
pub fn let_go(page: &Arc<dyn Page>) {
    relay::the().lost(page);
    kernels::none_left(page);
}

/// `page` was let go of at rest: no machine ran in it, and nothing asked
/// of it waited. Its machines are listed no more.
pub fn rested(page: &Arc<dyn Page>) {
    relay::the().lost(page);
    kernels::none_run(page);
}

/// Do one of the machine's tools for the instance `id`, whose kept files
/// are `files` (JSON, path to text): `list-files` or `run-command`, with
/// what the model gave. Gives back the page's own JSON, as
/// `web/kernel.rs` reads it: what the model is told, and the files as the
/// tool left them. Waits for it, at most `at_most`: for a job's thread
/// only, never the main thread (where the answer arrives) nor the host's.
///
/// Nothing in the app calls it yet but the check: an instance on a Mac
/// runs its commands on the Mac itself.
pub fn run(id: &str, files: &str, name: &str, given: &str, at_most: Duration) -> Result<String, String> {
    let page = in_the_app();
    page.ready()?;
    kernels::ask_and_wait(&page, "run", vec![id.to_string(), files.to_string(), name.to_string(), given.to_string()], at_most)
}

/// Do one piece of the chat's work in the machine of the session `id`
/// (`act` in `unkernel/tools.js`), and give the page's own JSON. The
/// answer arrives on the main thread, which goes on meanwhile.
pub async fn act(id: &str, what: &str, given: &str) -> Result<String, String> {
    let page = in_the_app();
    page.ready()?;
    let (came, waited) = futures_channel::oneshot::channel();
    kernels::ask(&page, "act", vec![id.to_string(), what.to_string(), given.to_string()], move |answer| {
        // Whoever waited may be gone.
        let _ = came.send(answer);
    });
    waited.await.unwrap_or_else(|_| Err("its Linux machine went away".to_string()))
}

/// Delete the disk `disk` of the machine `id`: its machine is stopped
/// first when it still runs. Asked of the app's hidden page, and not
/// waited for. `Err` where there is no page to ask (no window).
pub fn delete_disk(id: &str, disk: &str) -> Result<(), String> {
    let page = in_the_app();
    page.ready()?;
    kernels::forget_disk(&page, id, disk);
    Ok(())
}

/// A line for the person running the app: its terminal.
fn say(line: &str) {
    eprintln!("{line}");
}
