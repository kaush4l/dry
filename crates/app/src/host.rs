//! The host: what this app can do on the machine it was built for, said in
//! one place. Every other file asks here instead of keeping a `#[cfg]` of
//! its own, so what differs between a computer, a phone and a browser page
//! is read in this one file.
//!
//! | built for     | be a server | connect to one | run instances | in a folder of yours | a command (`run-command`) | the terminal tool | a terminal session | calls itself |
//! |---------------|-------------|----------------|---------------|----------------------|---------------------------|-------------------|--------------------|--------------|
//! | a computer    | yes         | yes            | yes, native   | yes                  | on this machine, after a yes | yes, after a yes | yes, native: your shell, `claude`, `codex` | `dry on a computer` |
//! | a phone       | no          | yes            | no (later)    | –                    | –                         | –                 | no (later)         | `dry on a phone` |
//! | a browser page| no          | not yet        | yes, embedded | no                   | in a kernel of its own, nobody asked | no     | yes, embedded: the shell of a kernel of its own | – |
//!
//! A terminal session (`sessions/`) starts in the same mode as an instance
//! (`MODE`): on a computer its program is the person's own shell, `claude`
//! or `codex`; in a browser page it is the shell of a Linux machine of the
//! session's own, inside the page. A phone starts none
//! (`CANNOT_OPEN_TERMINAL`). A Mac can do both: a session asked for in the
//! embedded mode (`sessions::start_in`) has its shell in a Linux machine
//! inside the app, kept in a hidden web view of the system's
//! (`kernel_host/`). A computer can also show a session that runs on the
//! server it is paired with, the connect mode (`sessions/there.rs`,
//! `sessions/connected.rs`); a phone and a page say why not.
//!
//! The tools themselves are one set, declared once in the core's tool table
//! (`dry_core::engine::declaration`); what differs here is the mode an
//! instance starts in (`MODE`), which says where its tools take effect.
//!
//! Each "no" is a sentence, so the person reads why, never a missing button
//! with no reason. The network tools that cannot work here are written
//! here too, each saying why (the end of this file).
//!
//! (`#[cfg(...)]`: the line or item under it is compiled only for the
//! targets it names: `target_family = "wasm"` is a browser page,
//! `target_os = "ios"` a phone. Java has no such thing: think of two
//! builds of one class, each with its own constant.)

use dry_core::engine::Card;
use dry_core::machine::Mode;

/// The mode an instance started here is in: where its tools take effect.
/// A browser page has no machine of its own to offer, so a kernel inside
/// the page is the machine; everywhere else it is the machine itself. Also
/// what an instance kept before there were modes reads as, and the mode a
/// terminal session started here is in.
#[cfg(target_family = "wasm")]
pub const MODE: Mode = Mode::Embedded;
#[cfg(not(target_family = "wasm"))]
pub const MODE: Mode = Mode::Native;

/// Why this app cannot be a server here, when it cannot. A browser page
/// cannot listen on the network; a phone pauses the app as soon as it
/// leaves the screen, which would drop every client.
#[cfg(target_family = "wasm")]
pub const CANNOT_SERVE: Option<&str> = Some("A browser page cannot listen on the network, so it cannot be a server.");
#[cfg(target_os = "ios")]
pub const CANNOT_SERVE: Option<&str> = Some("A phone pauses the app when it leaves the screen, so it would drop its clients: on a phone, connect to a server instead.");
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub const CANNOT_SERVE: Option<&str> = None;

/// Why this app cannot connect to a server here, when it cannot.
#[cfg(target_family = "wasm")]
pub const CANNOT_CONNECT: Option<&str> = Some("A browser page will connect through its own client, which is not built yet.");
#[cfg(not(target_family = "wasm"))]
pub const CANNOT_CONNECT: Option<&str> = None;

/// Why no instance runs on this machine itself, when none does. A phone
/// steers the instances of the server it is connected to; instances on the
/// phone itself are later work.
#[cfg(target_os = "ios")]
pub const CANNOT_RUN_HERE: Option<&str> = Some("On a phone, instances run on a server: connect to one to start them.");
#[cfg(not(target_os = "ios"))]
pub const CANNOT_RUN_HERE: Option<&str> = None;

/// Why no session's terminal can be started here, when none can. A
/// phone lets an app start no program, and the kernel a browser page
/// carries is not in the phone's app yet. (A page starts one in its own
/// kernel, the embedded mode: `sessions/embedded.rs`.)
#[cfg(target_os = "ios")]
pub const CANNOT_OPEN_TERMINAL: Option<&str> = Some("A terminal of the machine runs on a computer, and a phone lets an app start no program.");
#[cfg(not(target_os = "ios"))]
pub const CANNOT_OPEN_TERMINAL: Option<&str> = None;

/// Whether all agents and tabs share one instance: a browser keeps one,
/// with its disk. A computer runs as many as the person starts.
pub const ONE_INSTANCE: bool = cfg!(target_family = "wasm");

/// Where a session started here runs, in one sentence: what the sessions
/// page says over the buttons that start one.
#[cfg(target_family = "wasm")]
pub const WHERE_A_SESSION_RUNS: &str = "This browser has one instance: a Linux machine inside this page, which every agent works in. It reaches nothing outside itself but the package indexes of Python and npm: not your files, and not the network.";
#[cfg(target_os = "ios")]
pub const WHERE_A_SESSION_RUNS: &str = "A terminal of the machine runs on a computer, and a phone lets an app start no program.";
#[cfg(target_os = "macos")]
pub const WHERE_A_SESSION_RUNS: &str = "An instance is a Linux machine of its own, and reaches nothing outside itself. The others run on this computer, as you, in your home folder.";
#[cfg(not(any(target_family = "wasm", target_os = "ios", target_os = "macos")))]
pub const WHERE_A_SESSION_RUNS: &str = "It runs on this computer, as you, in your home folder.";

/// The real path of the folder a session's terminal starts in: the one
/// written, or the person's home folder when none is.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::sessions::place::chosen as folder_for_a_terminal;

/// In a browser page a session starts in its own machine's home folder,
/// and no folder of the person's can be written.
#[cfg(target_family = "wasm")]
pub use crate::sessions::embedded::folder as folder_for_a_terminal;

/// No terminal starts here, so it starts in no folder: it says why.
#[cfg(target_os = "ios")]
pub fn folder_for_a_terminal(_typed: Option<&str>) -> Result<String, String> {
    Err(CANNOT_OPEN_TERMINAL.unwrap_or_default().to_string())
}

/// The Linux machines this app runs now, and what each uses: a browser
/// page's own (`web/kernels.rs`, as it last asked), and the Mac app's, in
/// its hidden page (`kernel_host/kernels.rs`). Anywhere else there are
/// none: a program there runs on the machine itself.
#[cfg(target_family = "wasm")]
pub use crate::web::kernels::known as kernels;
#[cfg(target_os = "macos")]
pub use crate::kernel_host::known as kernels;
#[cfg(not(any(target_family = "wasm", target_os = "macos")))]
pub fn kernels() -> Vec<crate::sessions::kernels::Kernel> {
    Vec::new()
}

/// Do one piece of the chat's work in the Linux machine of a session
/// (`sessions/work.rs`): in the page's own, or the Mac app's.
#[cfg(target_family = "wasm")]
pub use crate::web::kernel::act as in_instance;
#[cfg(target_os = "macos")]
pub use crate::kernel_host::act as in_instance;
#[cfg(not(any(target_family = "wasm", target_os = "macos")))]
pub async fn in_instance(_id: &str, _what: &str, _given: &str) -> Result<String, String> {
    Err("No Linux machine runs on this device.".to_string())
}

/// A terminal in the agent's own folder of the instance `id`, by its name
/// in `terminals`: opened now when it is not yet.
#[cfg(target_family = "wasm")]
pub use crate::web::sessions::terminal_in;
/// Elsewhere an instance has the one terminal of the server page.
#[cfg(not(target_family = "wasm"))]
pub fn terminal_in(id: &str, _agent: &str, _folder: &str, _cx: &mut gpui::App) -> Result<String, String> {
    Ok(id.to_string())
}

/// The app an instance serves, live over a pane of the window: only a
/// browser page can lay another page over itself.
#[cfg(target_family = "wasm")]
pub use crate::web::preview;

/// Ask before the page is closed or loaded again, while something would be
/// lost. A window of a computer is closed as it always was.
#[cfg(target_family = "wasm")]
pub use crate::web::warn_before_leaving;
#[cfg(not(target_family = "wasm"))]
pub fn warn_before_leaving(_would_lose: bool) {}

/// Stop the Linux machine `id`, one that belongs to no session that runs
/// (an instance's): it ends now, and what was in its memory with it.
#[cfg(target_family = "wasm")]
pub use crate::web::kernels::stop as stop_kernel;

/// No Linux machine runs here, so none is stopped: it says why.
#[cfg(not(target_family = "wasm"))]
pub fn stop_kernel(id: &str) -> Result<String, String> {
    Err(format!("{id}: no Linux machine runs here. They run inside a browser page; here a program runs on the machine itself."))
}

/// Why an instance started here cannot work in a folder of the person's,
/// when it cannot.
#[cfg(target_family = "wasm")]
pub const CANNOT_CHOOSE_FOLDER: Option<&str> = Some("A browser page cannot reach your folders, so each instance gets a new one of its own, in this page's storage.");
#[cfg(target_os = "ios")]
pub const CANNOT_CHOOSE_FOLDER: Option<&str> = Some("On a phone no folder can be chosen: that is done on the computer the instances run on.");
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub const CANNOT_CHOOSE_FOLDER: Option<&str> = None;

/// Where an instance's folder is kept on this host, after its path.
#[cfg(target_family = "wasm")]
pub const STATE_PLACE: &str = "in this page's own storage";
#[cfg(not(target_family = "wasm"))]
pub const STATE_PLACE: &str = "in the app's state folder";

/// Where a model's endpoint file is kept, for the home page's form.
#[cfg(target_family = "wasm")]
pub const MODELS_PLACE: &str = "Kept in this page's own storage, by its name; start an instance to ask it.";
#[cfg(not(target_family = "wasm"))]
pub const MODELS_PLACE: &str = "Kept as models/<name>.md in the app's state folder; start an instance to ask it.";

/// How this device calls itself when it pairs: what the server's list shows.
/// A browser page does not pair yet.
#[cfg(target_os = "ios")]
pub const DEVICE_NAME: &str = "dry on a phone";
#[cfg(not(any(target_os = "ios", target_family = "wasm")))]
pub const DEVICE_NAME: &str = "dry on a computer";

/// The tools a computer offers an instance, as cards: the tool table's, for
/// the native mode, and the terminal, the same as the terminal program
/// offers. A card does not depend on the folder or the flag, so any will do
/// here; the real ones are given when a tool is run (`instances/worker.rs`).
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn offered() -> Vec<Card> {
    dry_agent::toolbox(std::path::Path::new("."), dry_agent::Stop::new()).cards()
}

/// The tools a phone offers: the three file tools only. A phone runs no
/// instance (`CANNOT_RUN_HERE`), so nothing here is ever run.
#[cfg(target_os = "ios")]
pub fn offered() -> Vec<Card> {
    dry_core::engine::Toolbox::of_files().cards()
}

/// The tools a browser page offers an instance: the tool table's, for the
/// embedded mode. The three file tools and `artifact` work on the folder
/// kept in the store (`web/worker.rs`), and `list-files` and `run-command`
/// are done by the instance's own Linux kernel (`web/kernel.rs`), on the
/// same folder. A page has no
/// shell of this machine's, so the terminal is not offered, and an engine
/// that names it is told so.
#[cfg(target_family = "wasm")]
pub fn offered() -> Vec<Card> {
    dry_core::engine::declaration::cards(MODE)
}

/// The sentence for an endpoint file that is not there, on a computer:
/// make the file in the state folder, or fill in the home page's form.
#[cfg(not(target_family = "wasm"))]
pub fn no_model(name: &str, file: &str) -> String {
    let example = crate::instances::models::ENDPOINT_EXAMPLE;
    format!(
        "No model to ask: fill in A model to ask on the models page (Settings, then Models), named {name}, or make the file {file} in the state folder, such as\n{example}\nthen press Try again."
    )
}

/// The sentence for an endpoint file that is not there, in a browser page:
/// the page has no folder to put it in, so its one way in is the home
/// page's form, which keeps it in the page's own storage.
#[cfg(target_family = "wasm")]
pub fn no_model(name: &str, _file: &str) -> String {
    let example = crate::instances::models::ENDPOINT_EXAMPLE;
    format!("No model to ask: fill in A model to ask on the models page (Settings, then Models), named {name}, such as\n{example}\nthen press Try again.")
}

/// The real path of a folder the person chose for an instance, or why it
/// cannot work there.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::instances::folders::chosen as folder_to_work_in;

/// No folder can be chosen here: it says why.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn folder_to_work_in(_store: &dyn crate::store::Store, _typed: &str) -> Result<String, String> {
    Err(CANNOT_CHOOSE_FOLDER.unwrap_or_default().to_string())
}

/// The folder an instance works in, to read what its files are now.
#[cfg(not(target_family = "wasm"))]
pub use crate::instances::folders::files_of;
#[cfg(target_family = "wasm")]
pub use crate::web::worker::files_of;

/// The same folder, for one who only looks at it (an instance's artifacts,
/// `instances/seeing.rs`): `None` when there is no folder yet, and looking
/// makes none.
#[cfg(not(target_family = "wasm"))]
pub use crate::instances::folders::files_to_look_at;
#[cfg(target_family = "wasm")]
pub use crate::web::worker::files_to_look_at;

// What the network tools do here: the work where it can be done, else the
// reason it cannot. (`pub use`: the same name, done by the module that
// does the network.)

/// Remove a paired device: it can no longer reach the server.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::serve::devices::forget_in as forget_device;

/// A server cannot run here, so no device was ever paired here.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn forget_device(_store: &dyn crate::store::Store, id: &str) -> Result<String, String> {
    Err(format!("{id}: no device is paired here. {}", CANNOT_SERVE.unwrap_or_default()))
}

/// Give a paired device another grant: what it may do from its next
/// request on.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::serve::devices::grant_in as grant_device;

/// A server cannot run here, so no device was ever paired here.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn grant_device(_store: &dyn crate::store::Store, id: &str, _grant: dry_core::remote::Grant) -> Result<String, String> {
    Err(format!("{id}: no device is paired here. {}", CANNOT_SERVE.unwrap_or_default()))
}

/// Which page for phones this machine's server answers, its version and
/// size, or why none: read from the state folder and `DRY_WEB`
/// (`serve/web.rs`).
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn web_client(store: &dyn crate::store::Store) -> Result<String, String> {
    let state = store.state_folder().ok_or(NO_FOLDER_FOR_THE_PAGE)?;
    Ok(crate::serve::web::said(state, crate::serve::web::named().as_deref()))
}

/// Fetch the page for phones from the published site into the state
/// folder (`serve/web_fetch.rs`): every step it said, one a line, and
/// what is kept now last. It answers when the fetch is done, not before.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn fetch_web_client(store: &dyn crate::store::Store) -> Result<String, String> {
    let state = store.state_folder().ok_or(NO_FOLDER_FOR_THE_PAGE)?;
    let mut lines = Vec::new();
    let done = crate::serve::web_fetch::fetch(state, crate::serve::web_fetch::asked_from().as_deref(), &mut |line| lines.push(line.to_string()))?;
    lines.push(done);
    Ok(lines.join("\n"))
}

/// Why a state that is in no folder on this machine's disk keeps no page.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
const NO_FOLDER_FOR_THE_PAGE: &str = "The page for phones is kept in the state folder on this machine's disk, and this state is in none.";

/// No server runs here, so no page is kept for one to answer with.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn web_client(_store: &dyn crate::store::Store) -> Result<String, String> {
    Err(format!("No page for phones is kept here. {}", CANNOT_SERVE.unwrap_or_default()))
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn fetch_web_client(_store: &dyn crate::store::Store) -> Result<String, String> {
    Err(format!("No page for phones is fetched here. {}", CANNOT_SERVE.unwrap_or_default()))
}

#[cfg(not(target_family = "wasm"))]
pub use crate::connect::{connect_by_link, disconnect, look_at_server, pair_with_server};

/// What the tools of the connect mode do on a computer: each asks the
/// server this app is paired with (`sessions/there.rs`), and a session of
/// that server is shown and typed into here.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::sessions::there::{attach as attach_there, far_sessions, open as open_there, remove as remove_there, stop as stop_there};

/// Why this app shows no session that runs on another dry, where it
/// cannot: a phone shows no terminal yet, and a browser page has no
/// client yet. Each tool of the connect mode says it.
#[cfg(target_family = "wasm")]
const CANNOT_ATTACH: &str = "A browser page will reach a server's sessions through its own client, which is not built yet.";
#[cfg(target_os = "ios")]
const CANNOT_ATTACH: &str = "A phone shows no terminal yet, so it attaches to no session of a server: a computer does.";

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn far_sessions(_store: &dyn crate::store::Store) -> Result<String, String> {
    Err(CANNOT_ATTACH.to_string())
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn attach_there(_store: &dyn crate::store::Store, _id: &str) -> Result<crate::sessions::Session, String> {
    Err(CANNOT_ATTACH.to_string())
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn open_there(_store: &dyn crate::store::Store, _kind: &str, _folder: Option<&str>) -> Result<crate::sessions::Session, String> {
    Err(CANNOT_ATTACH.to_string())
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn stop_there(_store: &dyn crate::store::Store, _id: &str) -> Result<String, String> {
    Err(CANNOT_ATTACH.to_string())
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn remove_there(_store: &dyn crate::store::Store, _id: &str) -> Result<String, String> {
    Err(CANNOT_ATTACH.to_string())
}

/// A browser page cannot connect yet: each connect tool says why.
#[cfg(target_family = "wasm")]
pub fn connect_by_link(_store: &dyn crate::store::Store, _link: &str) -> Result<String, String> {
    Err(CANNOT_CONNECT.unwrap_or_default().to_string())
}

#[cfg(target_family = "wasm")]
pub fn look_at_server(_store: &dyn crate::store::Store, _address: &str) -> Result<String, String> {
    Err(CANNOT_CONNECT.unwrap_or_default().to_string())
}

#[cfg(target_family = "wasm")]
pub fn pair_with_server(_store: &dyn crate::store::Store, _code: &str) -> Result<String, String> {
    Err(CANNOT_CONNECT.unwrap_or_default().to_string())
}

#[cfg(target_family = "wasm")]
pub fn disconnect(_store: &dyn crate::store::Store) -> Result<String, String> {
    Ok("not connected to a server".to_string())
}
