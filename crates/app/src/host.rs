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
//! | built for     | turns speech into words | says words aloud | the same by a model in the app, or a server |
//! |---------------|-------------------------|------------------|------|
//! | a Mac         | yes, on the Mac alone   | yes              | yes  |
//! | another computer, a phone | not yet     | not yet          | not yet: no microphone or loudspeaker is reached |
//! | a browser page| where the browser can; the page says when the sound leaves | where the browser can | no: one thread is too slow (docs/models.md) |
//!
//! Windows is a computer that starts no terminal and runs no command yet,
//! nor a program that an engine's or a model's file names
//! (`dry_agent::shell`).
//! What is expected of each system is a table too, in `targets.rs`, and a
//! test holds this file to it.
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
//! The chat's agents work in the sandbox (a browser page, a Mac), on this
//! computer (a Mac, Linux), or nowhere (a phone): `sandbox`, `computer` and
//! `on_this_computer` say which there is, and `sessions/work.rs` picks.
//!
//! Low power (`saves_power`): a computer and a phone say when the system is
//! in it; a browser page is told of the battery at most, and by Chrome's
//! kind alone, so elsewhere the person turns it on themselves.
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

use dry_core::ui::{Word, word};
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

/// What a `CANNOT_…` below says in an error, which a program and a model
/// read too: in the first language, as every error is.
// (`allow(dead_code)`: a computer lacks nothing that is refused so.)
#[allow(dead_code)]
fn refused(cannot: Option<Word>) -> String {
    cannot.map(|why| dry_core::ui::LANGUAGES[0].say(why)).unwrap_or_default().to_string()
}

/// Why this app cannot be a server here, when it cannot. A browser page
/// cannot listen on the network; a phone pauses the app as soon as it
/// leaves the screen, which would drop every client.
#[cfg(target_family = "wasm")]
pub const CANNOT_SERVE: Option<Word> = Some(word::HOST_PAGE_NO_SERVER);
#[cfg(target_os = "ios")]
pub const CANNOT_SERVE: Option<Word> = Some(word::HOST_PHONE_NO_SERVER);
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub const CANNOT_SERVE: Option<Word> = None;

/// Why this app cannot connect to a server here, when it cannot.
#[cfg(target_family = "wasm")]
pub const CANNOT_CONNECT: Option<Word> = Some(word::HOST_PAGE_NO_COMPUTER_HERE);
#[cfg(not(target_family = "wasm"))]
pub const CANNOT_CONNECT: Option<Word> = None;

/// Why no instance runs on this machine itself, when none does. A phone
/// steers the instances of the server it is connected to; instances on the
/// phone itself are later work.
#[cfg(target_os = "ios")]
pub const CANNOT_RUN_HERE: Option<Word> = Some(word::HOST_PHONE_NO_INSTANCE);
#[cfg(not(target_os = "ios"))]
pub const CANNOT_RUN_HERE: Option<Word> = None;

/// Why no session's terminal can be started here, when none can. A
/// phone lets an app start no program, and the kernel a browser page
/// carries is not in the phone's app yet. (A page starts one in its own
/// kernel, the embedded mode: `sessions/embedded.rs`.)
#[cfg(target_os = "ios")]
pub const CANNOT_OPEN_TERMINAL: Option<Word> = Some(word::HOST_PHONE_NO_TERMINAL);
#[cfg(windows)]
pub const CANNOT_OPEN_TERMINAL: Option<Word> = Some(word::HOST_WINDOWS_NO_TERMINAL);
#[cfg(not(any(windows, target_os = "ios")))]
pub const CANNOT_OPEN_TERMINAL: Option<Word> = None;

/// Whether the person places the app's window and sizes it. A phone and a
/// browser give the app its room, and it follows that.
pub const HAS_WINDOWS: bool = cfg!(not(any(target_family = "wasm", target_os = "ios", target_os = "android")));

/// Whether all agents and tabs share one instance: a browser keeps one,
/// with its disk. A computer runs as many as the person starts.
pub const ONE_INSTANCE: bool = cfg!(target_family = "wasm");

/// Where a session started here runs, in one sentence: what the sessions
/// page says over the buttons that start one.
#[cfg(target_family = "wasm")]
pub const WHERE_A_SESSION_RUNS: Word = word::HOST_PAGE_SESSIONS;
#[cfg(target_os = "ios")]
pub const WHERE_A_SESSION_RUNS: Word = word::HOST_PHONE_NO_TERMINAL;
#[cfg(target_os = "macos")]
pub const WHERE_A_SESSION_RUNS: Word = word::HOST_MAC_SESSIONS;
#[cfg(windows)]
pub const WHERE_A_SESSION_RUNS: Word = word::HOST_WINDOWS_NO_TERMINAL;
#[cfg(not(any(target_family = "wasm", target_os = "ios", target_os = "macos", windows)))]
pub const WHERE_A_SESSION_RUNS: Word = word::HOST_COMPUTER_SESSIONS;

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
    Err(refused(CANNOT_OPEN_TERMINAL))
}

/// Go on with an instance in a terminal of this computer (`sessions::goes_on`).
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn goes_on(store: &dyn crate::store::Store, id: &str) -> Result<crate::sessions::Session, String> {
    crate::sessions::goes_on(store, id)
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn goes_on(_store: &dyn crate::store::Store, id: &str) -> Result<crate::sessions::Session, String> {
    Err(format!("{id}: a terminal opens on the computer itself, in the app there."))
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

/// Why no Linux machine runs in this app, where it has none.
#[cfg(any(test, not(any(target_family = "wasm", target_os = "macos"))))]
const NO_MACHINE: &str = "No Linux machine runs on this device.";

/// Why the person can let no Linux machine here reach a network
/// (`sessions/machine.rs`), when they cannot.
#[cfg(target_os = "macos")]
pub const CANNOT_CARRY_A_NETWORK: Option<Word> = None;
#[cfg(target_family = "wasm")]
pub const CANNOT_CARRY_A_NETWORK: Option<Word> = Some(word::HOST_PAGE_NO_NETWORK);
#[cfg(not(any(target_family = "wasm", target_os = "macos")))]
pub const CANNOT_CARRY_A_NETWORK: Option<Word> = Some(word::HOST_NO_MACHINE);

/// Do one piece of the chat's work in the Linux machine of a session
/// (`sessions/work.rs`): in the page's own, or the Mac app's.
#[cfg(target_family = "wasm")]
pub use crate::web::kernel::act as in_instance;
#[cfg(target_os = "macos")]
pub use crate::kernel_host::act as in_instance;
#[cfg(not(any(target_family = "wasm", target_os = "macos")))]
pub async fn in_instance(_id: &str, _what: &str, _given: &str) -> Result<String, String> {
    Err(NO_MACHINE.to_string())
}

/// The sandbox the chat's agents work in, as they are told of it, or why
/// there is none here.
#[cfg(any(target_family = "wasm", target_os = "macos"))]
pub fn sandbox() -> Result<chat::Known, String> {
    Ok(chat::Known::sandbox())
}
#[cfg(not(any(target_family = "wasm", target_os = "macos")))]
pub fn sandbox() -> Result<chat::Known, String> {
    Err("No Linux machine runs on this device, so no agent works in a sandbox here.".to_string())
}

/// This computer, for the chat's agents that work on it (`computer.rs`):
/// what they are told of it, the folder theirs are in, and one piece of
/// their work.
#[cfg(all(unix, not(target_os = "ios")))]
pub use dry_agent::computer::why_it_cannot_hold;
#[cfg(all(unix, not(target_os = "ios")))]
pub use crate::computer::{act as on_this_computer, end_all as end_computers_programs, folder as computers_home, known as computer, note_in as note_programs_in, look_round as look_round_the_computer};

/// Why no agent works on the machine this was built for, when none can.
#[cfg(target_family = "wasm")]
pub const CANNOT_USE_THIS_COMPUTER: Option<Word> = Some(word::HOST_PAGE_NO_COMPUTER);
#[cfg(target_os = "ios")]
pub const CANNOT_USE_THIS_COMPUTER: Option<Word> = Some(word::HOST_PHONE_NO_COMPUTER);
#[cfg(not(any(unix, target_family = "wasm")))]
pub const CANNOT_USE_THIS_COMPUTER: Option<Word> = Some(word::HOST_OTHER_NO_COMPUTER);
#[cfg(all(unix, not(target_os = "ios")))]
pub const CANNOT_USE_THIS_COMPUTER: Option<Word> = None;

#[cfg(not(all(unix, not(target_os = "ios"))))]
pub fn computer(_home: &str) -> Result<chat::Known, String> {
    Err(refused(CANNOT_USE_THIS_COMPUTER))
}
#[cfg(not(all(unix, not(target_os = "ios"))))]
pub fn computers_home(_home: &str) -> Result<std::path::PathBuf, String> {
    Err(refused(CANNOT_USE_THIS_COMPUTER))
}
#[cfg(not(all(unix, not(target_os = "ios"))))]
pub async fn on_this_computer(_home: &str, _closed: Option<&std::path::Path>, _what: &str, _given: &str) -> Result<String, String> {
    Err(refused(CANNOT_USE_THIS_COMPUTER))
}
#[cfg(not(all(unix, not(target_os = "ios"))))]
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub fn look_round_the_computer() {}
#[cfg(not(all(unix, not(target_os = "ios"))))]
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub fn end_computers_programs() {}

/// The app's state folder, which no agent's files reach: where there is a
/// disk to have one on.
#[cfg(not(target_family = "wasm"))]
pub fn state_folder(store: &dyn crate::store::Store) -> Option<std::path::PathBuf> {
    store.state_folder().map(std::path::Path::to_path_buf)
}
#[cfg(target_family = "wasm")]
pub fn state_folder(_store: &dyn crate::store::Store) -> Option<std::path::PathBuf> {
    None
}

/// Whether what a server gives is shown inside the app: a page of a
/// browser can lay another over itself. On a computer it is opened in the
/// person's own browser.
pub const HAS_PREVIEW: bool = cfg!(target_family = "wasm");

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

/// Whether the system saves power now. GPUI reads it (macOS and iOS: the low
/// power mode; Windows: the battery saver; Linux: the power-saver profile).
#[cfg(not(target_family = "wasm"))]
pub fn saves_power(cx: &gpui::App) -> bool {
    cx.power_mode() == gpui::PowerMode::LowPower
}
/// A browser says no such thing: it goes by the battery, where that is told.
#[cfg(target_family = "wasm")]
pub use crate::web::battery::{follow as follow_power, is_low as saves_power};
/// GPUI follows the system's mode by itself.
#[cfg(not(target_family = "wasm"))]
pub fn follow_power(_cx: &mut gpui::App) {}

/// A Mac slows an app down whose window is covered: its clocks and its
/// network then answer after 10 to 20 seconds, and with them a model's words,
/// a task's next step and whoever asks the app's server. This app works for the
/// person while they look elsewhere, so it asks not to be slowed, for as long
/// as it runs. The Mac itself may still go to sleep.
#[cfg(target_os = "macos")]
pub fn keeps_its_pace() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    let why = NSString::from_str("tasks, chats and sessions go on while the window is covered");
    let asked = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &why);
    // It counts until it is let go of, and that is when the app ends.
    std::mem::forget(asked);
}
/// Elsewhere no system does that to an app with a window, or none lets it be asked.
#[cfg(not(target_os = "macos"))]
pub fn keeps_its_pace() {}

/// Stop the Linux machine `id`, one that belongs to no session that runs
/// (an instance's): it ends now, and what was in its memory with it.
#[cfg(target_family = "wasm")]
pub use crate::web::kernels::stop as stop_kernel;

/// No Linux machine runs here, so none is stopped: it says why.
#[cfg(not(target_family = "wasm"))]
pub fn stop_kernel(id: &str) -> Result<String, String> {
    Err(format!("{id}: no Linux machine runs here. They run inside a browser page; here a program runs on the machine itself."))
}

/// What turns speech into words here (`dry_core::voice`): on a Mac the
/// system's own recogniser, held to this computer; in a browser that of
/// the computer it is paired with, or else the browser's; elsewhere none is built yet, and it says so.
#[cfg(target_os = "macos")]
pub fn listener() -> Box<dyn dry_core::voice::Listener> {
    Box::new(crate::mac_voice::Microphone::new())
}
#[cfg(target_family = "wasm")]
pub fn listener() -> Box<dyn dry_core::voice::Listener> {
    Box::new(crate::web::lent::Ears::new())
}
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub fn listener() -> Box<dyn dry_core::voice::Listener> {
    Box::new(crate::voice::NotBuilt)
}

/// The computer that turns what is dictated here into words, where a page has one that does; none: this device does,
/// or whoever `listener` says.
#[cfg(target_family = "wasm")]
pub use crate::web::lent::hears_at;
#[cfg(not(target_family = "wasm"))]
pub fn hears_at(_language: &str) -> Option<String> {
    None
}

/// What says words aloud here: the system's voices; in a browser that of the computer it is paired with, or else the
/// browser's.
#[cfg(target_os = "macos")]
pub fn speaker() -> Box<dyn dry_core::voice::Speaker> {
    Box::new(crate::mac_voice::MacVoice::new())
}
#[cfg(target_family = "wasm")]
pub fn speaker() -> Box<dyn dry_core::voice::Speaker> {
    Box::new(crate::web::lent::Mouth::new())
}
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub fn speaker() -> Box<dyn dry_core::voice::Speaker> {
    Box::new(crate::voice::NotBuilt)
}

/// The microphone and the loudspeaker as sound alone, for a model that hears or speaks.
#[cfg(target_os = "macos")]
pub fn microphone() -> Box<dyn dry_core::voice::Microphone> {
    Box::new(crate::mac_voice::PlainMicrophone::new())
}
#[cfg(not(target_os = "macos"))]
pub fn microphone() -> Box<dyn dry_core::voice::Microphone> {
    Box::new(crate::voice::NotBuilt)
}
#[cfg(target_os = "macos")]
pub fn loudspeaker() -> Box<dyn dry_core::voice::Loudspeaker> {
    Box::new(crate::mac_voice::PlainLoudspeaker::new())
}
#[cfg(not(target_os = "macos"))]
pub fn loudspeaker() -> Box<dyn dry_core::voice::Loudspeaker> {
    Box::new(crate::voice::NotBuilt)
}

/// Why a model that hears or speaks is not run in this app here; none: it is. A page's reason is the
/// model's own, as it was measured (`not-in-a-page` in its file).
#[cfg(target_family = "wasm")]
pub fn cannot_run(model: &dry_core::models::Model) -> Option<dry_core::voice::Why> {
    Some(dry_core::voice::Why::NotInAPage(model.not_in_a_page.clone()))
}
#[cfg(target_os = "macos")]
pub fn cannot_run(_model: &dry_core::models::Model) -> Option<dry_core::voice::Why> {
    None
}
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub fn cannot_run(_model: &dry_core::models::Model) -> Option<dry_core::voice::Why> {
    Some(dry_core::voice::Why::NotBuilt)
}

/// Why no program that hears or speaks is started here; none: it is. (A computer with no microphone built in this app
/// still lends one to a paired page: `serve/voice.rs`.)
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub const CANNOT_START_A_PLUG: Option<dry_core::voice::Why> = Some(dry_core::voice::Why::NotBuilt);
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub const CANNOT_START_A_PLUG: Option<dry_core::voice::Why> = None;

/// Why no server is asked to hear or to speak here, when none is.
#[cfg(target_family = "wasm")]
pub const CANNOT_ASK_TO_SPEAK: Option<dry_core::voice::Why> = Some(dry_core::voice::Why::NotBuilt);
#[cfg(target_os = "macos")]
pub const CANNOT_ASK_TO_SPEAK: Option<dry_core::voice::Why> = None;
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub const CANNOT_ASK_TO_SPEAK: Option<dry_core::voice::Why> = Some(dry_core::voice::Why::NotBuilt);

/// Read a model of this shape into memory, from its files.
#[cfg(target_os = "macos")]
pub fn load_model(shape: &str, parts: &[dry_core::voice::Part]) -> Result<dry_core::voice::Worker, dry_core::voice::Why> {
    dry_speech::load(shape, parts).map_err(|why| dry_core::voice::Why::Failed(why.to_string()))
}
#[cfg(not(target_os = "macos"))]
pub fn load_model(_shape: &str, _parts: &[dry_core::voice::Part]) -> Result<dry_core::voice::Worker, dry_core::voice::Why> {
    Err(dry_core::voice::Why::NotBuilt)
}

/// A server that hears or speaks, ready to be asked; and a model's files, fetched.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::models::{fetch::fetch as fetch_model, plug::start as start_plug, server::ask as ask_server};
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn start_plug(_model: &dry_core::models::Model) -> Result<dry_core::voice::Worker, dry_core::voice::Why> {
    Err(dry_core::voice::Why::NotBuilt)
}
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn ask_server(_model: &dry_core::models::Model, _values: &[(String, String)]) -> Result<dry_core::voice::Worker, dry_core::voice::Why> {
    Err(dry_core::voice::Why::NotBuilt)
}
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn fetch_model(_state: &std::path::Path, model: &dry_core::models::Model) -> Result<String, String> {
    Err(format!("{}: no model runs in this app here, so none is fetched.", model.name))
}

/// What a variable of this program's environment holds: a server's key. A page has none.
#[cfg(not(target_family = "wasm"))]
pub fn variable(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|held| !held.is_empty())
}
#[cfg(target_family = "wasm")]
pub fn variable(_name: &str) -> Option<String> {
    None
}

/// How many bytes are free where `path` is; none: it is not known here.
#[cfg(all(unix, not(target_os = "ios")))]
pub fn free_room(path: &std::path::Path) -> Option<u64> {
    let found = rustix::fs::statvfs(path).ok()?;
    Some(found.f_bavail * found.f_frsize)
}
#[cfg(windows)]
pub fn free_room(_path: &std::path::Path) -> Option<u64> {
    None
}

/// Whether this is a page of a browser: some parameters mean something only there, others only elsewhere.
pub const IS_A_PAGE: bool = cfg!(target_family = "wasm");

/// How long these words last when said, as sound that nobody hears: a
/// Mac's check of its voices (`--check-senses`). Elsewhere none is made.
#[cfg(target_os = "macos")]
pub fn lasts_when_said(what: &dry_core::voice::Say) -> Option<Result<std::time::Duration, dry_core::voice::Why>> {
    Some(crate::mac_voice::lasts(what))
}
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub fn lasts_when_said(_what: &dry_core::voice::Say) -> Option<Result<std::time::Duration, dry_core::voice::Why>> {
    None
}

/// What the system or the browser gives this app, and takes back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Permission {
    Microphone,
    /// To have what is heard turned into words.
    Recognition,
    /// Notices outside the app's window.
    Notices,
    /// That what the app keeps is not cleared when the disk runs short.
    KeptStorage,
}

impl Permission {
    pub const EVERY: [Permission; 4] = [Permission::Microphone, Permission::Recognition, Permission::Notices, Permission::KeptStorage];
}

/// How one stands with the system, as it says without asking the person.
// (`cfg_attr(ios, allow(dead_code))`: a phone gives none of these yet.)
#[cfg_attr(target_os = "ios", allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    Given,
    NotAsked,
    /// The system or the browser does not tell an app, or did not answer yet.
    NotTold,
    Refused,
    /// There is none here to be given: why, in a sentence.
    NotHere(String),
}

/// How each stands (`held`) and is looked at again; the system's own
/// question to the person, and its settings, where it has any that can be
/// opened from here; and who gives it, in words.
#[cfg(target_os = "macos")]
pub use crate::mac_permissions::{ask_for, held, look_at_permissions, open_settings_of, settings_button, who_gives};
#[cfg(target_family = "wasm")]
pub use crate::web::permissions::{ask_for, held, look_at_permissions, open_settings_of, settings_button, who_gives};

/// Elsewhere nothing is built that listens, and the system asks nobody.
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
mod no_permissions {
    use dry_core::ui::{Language, Word, word};

    use super::{Held, Permission};

    pub fn held(permission: Permission, language: &Language) -> Held {
        match permission {
            Permission::Microphone | Permission::Recognition => Held::NotHere(dry_core::voice::Why::NotBuilt.said(language)),
            Permission::Notices if cfg!(target_os = "ios") => Held::NotHere(language.say(word::PERMISSIONS_NOTICES_ON_A_PHONE).to_string()),
            Permission::Notices | Permission::KeptStorage => Held::Given,
        }
    }
    pub fn look_at_permissions() {}
    pub fn ask_for(_: Permission) -> Result<(), String> {
        Err("this system is asked for nothing".to_string())
    }
    pub fn settings_button(_: Permission) -> Option<Word> {
        None
    }
    pub fn open_settings_of(_: Permission) -> Result<(), String> {
        Err("this system's settings are not opened from here".to_string())
    }
    pub fn who_gives(_: Permission) -> Option<Word> {
        None
    }
}
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub use no_permissions::{ask_for, held, look_at_permissions, open_settings_of, settings_button, who_gives};

/// What gives an app its permissions here: the system, or the browser.
#[cfg(target_family = "wasm")]
pub const THE_SYSTEM: crate::permissions::Source = crate::permissions::Source::Browser;
#[cfg(not(target_family = "wasm"))]
pub const THE_SYSTEM: crate::permissions::Source = crate::permissions::Source::System;

/// The notices in words: on, not asked for yet, and refused. A page's are sent by the computer it is paired with.
#[cfg(target_family = "wasm")]
pub const NOTICES: [dry_core::ui::Word; 3] = [dry_core::ui::word::PERMISSIONS_NOTICES_PAGE_ON, dry_core::ui::word::PERMISSIONS_NOTICES_PAGE_ASKS, dry_core::ui::word::PERMISSIONS_NOTICES_PAGE_OFF];
#[cfg(not(target_family = "wasm"))]
pub const NOTICES: [dry_core::ui::Word; 3] = [dry_core::ui::word::PERMISSIONS_NOTICES_READY, dry_core::ui::word::PERMISSIONS_NOTICES_ASKS, dry_core::ui::word::PERMISSIONS_NOTICES_OFF];

/// Where what the app keeps is, in a sentence.
#[cfg(target_family = "wasm")]
pub const WHERE_IT_IS_KEPT: dry_core::ui::Word = dry_core::ui::word::PERMISSIONS_STORAGE_PAGE;
#[cfg(not(target_family = "wasm"))]
pub const WHERE_IT_IS_KEPT: dry_core::ui::Word = dry_core::ui::word::PERMISSIONS_STORAGE_FOLDER;

/// Whether the system asks the person about devices near them, and tells no
/// app what they answered.
pub const ASKS_ABOUT_DEVICES_NEARBY: bool = cfg!(any(target_os = "macos", target_os = "ios"));

/// Why no agent is given a picture of the app's pages here (`picture.rs`).
#[cfg(any(target_os = "macos", target_family = "wasm"))]
pub const CANNOT_LOOK: Option<Word> = None;
#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
pub const CANNOT_LOOK: Option<Word> = Some(word::HOST_NO_LOOKING);

/// Why no program that an agent's file names (an MCP server) is started
/// here, when none is.
#[cfg(not(target_family = "wasm"))]
pub fn cannot_start_programs() -> Option<&'static str> {
    dry_core::engine::served::refused_in(Some(MODE)).or(dry_agent::shell::CANNOT_START)
}
#[cfg(target_family = "wasm")]
pub fn cannot_start_programs() -> Option<&'static str> {
    dry_core::engine::served::refused_in(Some(MODE))
}

/// Why an instance started here cannot work in a folder of the person's,
/// when it cannot.
#[cfg(target_family = "wasm")]
pub const CANNOT_CHOOSE_FOLDER: Option<Word> = Some(word::HOST_PAGE_NO_FOLDER);
#[cfg(target_os = "ios")]
pub const CANNOT_CHOOSE_FOLDER: Option<Word> = Some(word::HOST_PHONE_NO_FOLDER);
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub const CANNOT_CHOOSE_FOLDER: Option<Word> = None;

/// Where an instance's folder is kept on this host, after its path.
#[cfg(target_family = "wasm")]
pub const STATE_PLACE: Word = word::HOST_PAGE_STATE;
#[cfg(not(target_family = "wasm"))]
pub const STATE_PLACE: Word = word::HOST_APP_STATE;

/// How this device calls itself when it pairs: what the server's list shows.
/// A browser page does not pair yet.
#[cfg(target_os = "ios")]
pub const DEVICE_NAME: &str = "dry on a phone";
#[cfg(not(any(target_os = "ios", target_family = "wasm")))]
pub const DEVICE_NAME: &str = "dry on a computer";

/// The tools a computer offers an instance, as cards: the tool table's, for
/// the native mode, and the terminal, the same as the terminal program
/// offers. A card does not depend on the folder or the flag, so any will do
/// here; the real ones are given when a tool is run (`instances/worker.rs`),
/// from the same toolbox. Where no command can be started (a phone, which
/// runs no instance either; Windows) that toolbox is the three file tools.
#[cfg(not(target_family = "wasm"))]
pub fn offered() -> Vec<Card> {
    dry_agent::toolbox(std::path::Path::new("."), dry_agent::Stop::new()).cards()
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
/// add it on the page Models, or make the file in the state folder.
#[cfg(not(target_family = "wasm"))]
pub fn no_model(_name: &str, file: &str) -> String {
    let example = crate::instances::models::ENDPOINT_EXAMPLE;
    format!(
        "No model to ask: add one on the page Models and use it, or make the file {file} in the state folder, such as\n{example}\nthen press Try again."
    )
}

/// The sentence for an endpoint file that is not there, in a browser page:
/// the page has no folder to put it in, so it is added on the page Models,
/// which keeps it in the page's own storage.
#[cfg(target_family = "wasm")]
pub fn no_model(name: &str, _file: &str) -> String {
    let example = crate::instances::models::ENDPOINT_EXAMPLE;
    format!("No model to ask: add one on the page Models and use it, or save one named {name}, such as\n{example}\nthen press Try again.")
}

/// The real path of a folder the person chose for an instance, or why it
/// cannot work there.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::instances::folders::chosen as folder_to_work_in;

/// No folder can be chosen here: it says why.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn folder_to_work_in(_store: &dyn crate::store::Store, _typed: &str) -> Result<String, String> {
    Err(refused(CANNOT_CHOOSE_FOLDER))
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
    Err(format!("{id}: no device is paired here. {}", refused(CANNOT_SERVE)))
}

/// Give a paired device another grant: what it may do from its next
/// request on.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub use crate::serve::devices::grant_in as grant_device;

/// A server cannot run here, so no device was ever paired here.
#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn grant_device(_store: &dyn crate::store::Store, id: &str, _grant: dry_core::remote::Grant) -> Result<String, String> {
    Err(format!("{id}: no device is paired here. {}", refused(CANNOT_SERVE)))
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
    Err(format!("No page for phones is kept here. {}", refused(CANNOT_SERVE)))
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn fetch_web_client(_store: &dyn crate::store::Store) -> Result<String, String> {
    Err(format!("No page for phones is fetched here. {}", refused(CANNOT_SERVE)))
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
const CANNOT_ATTACH: &str = "A browser page will reach a server's sessions only as the agents that work there: a terminal of the computer is not shown in a page yet.";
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

/// A browser page is a client of the dry that served it, and of no other: each connect tool says how.
#[cfg(target_family = "wasm")]
pub fn connect_by_link(_store: &dyn crate::store::Store, _link: &str) -> Result<String, String> {
    Err(refused(Some(word::HOST_PAGE_NOT_PAIRED)))
}

#[cfg(target_family = "wasm")]
pub fn look_at_server(_store: &dyn crate::store::Store, _address: &str) -> Result<String, String> {
    Err(refused(Some(word::HOST_PAGE_NOT_PAIRED)))
}

#[cfg(target_family = "wasm")]
pub fn pair_with_server(_store: &dyn crate::store::Store, _code: &str) -> Result<String, String> {
    Err(refused(Some(word::HOST_PAGE_NOT_PAIRED)))
}

#[cfg(target_family = "wasm")]
pub use crate::web::connect::disconnect;

/// The system this was built for, as a column of the table in `targets.rs`.
/// One that has no column does not compile its tests.
#[cfg(all(test, target_os = "macos"))]
pub const HERE: crate::targets::Target = crate::targets::Target::Mac;
#[cfg(all(test, target_os = "linux"))]
pub const HERE: crate::targets::Target = crate::targets::Target::Linux;
#[cfg(all(test, windows))]
pub const HERE: crate::targets::Target = crate::targets::Target::Windows;
#[cfg(all(test, target_os = "ios"))]
pub const HERE: crate::targets::Target = crate::targets::Target::Phone;
#[cfg(all(test, target_family = "wasm"))]
pub const HERE: crate::targets::Target = crate::targets::Target::Browser;

/// Whether documents can be kept where this system keeps the app's own: in
/// a folder of files, or in a browser in the page's storage. What is kept is
/// read back by a store opened anew, as after the app starts again.
#[cfg(all(test, not(target_family = "wasm")))]
async fn files_found() -> Result<(), String> {
    use crate::store::Files;
    // (A folder for each thread: the tests run beside each other.)
    let folder = std::env::temp_dir().join(format!("dry-targets-{}-{:?}", std::process::id(), std::thread::current().id()));
    let kept = crate::targets::keep(&Files::new(&folder)).and_then(|()| crate::targets::is_kept(&Files::new(&folder)));
    let _ = std::fs::remove_dir_all(&folder);
    kept
}
#[cfg(all(test, target_family = "wasm"))]
async fn files_found() -> Result<(), String> {
    crate::web::keeps_a_document("t-targets.db").await
}

/// Why no model that hears or speaks runs in the app itself here; none when one can.
pub fn no_models() -> Option<dry_core::voice::Why> {
    let ours = dry_core::models::shipped().iter().filter(|model| model.runs == dry_core::models::Runs::Here);
    ours.filter_map(cannot_run).chain(CANNOT_ASK_TO_SPEAK).next()
}

/// Whether the app can do this here, or why not: asked of what the app
/// itself goes by, so `targets.rs` can hold its table against it.
#[cfg(test)]
pub async fn found(ability: crate::targets::Ability) -> Result<(), String> {
    use crate::targets::Ability;
    match ability {
        Ability::KeepFiles => files_found().await,
        Ability::Serve => unless(CANNOT_SERVE.map(|why| dry_core::ui::LANGUAGES[0].say(why))).and_then(|()| own_host_found()),
        Ability::Connect => unless(CANNOT_CONNECT.map(|why| dry_core::ui::LANGUAGES[0].say(why))),
        Ability::RunAgents => unless(CANNOT_RUN_HERE.map(|why| dry_core::ui::LANGUAGES[0].say(why))),
        Ability::Sandbox => sandbox_found().await,
        Ability::ThisComputer => computer("~/dry").map(|_| ()).and_then(|()| match MODE == Mode::Native && offered().iter().any(|card| card.name == "run-command") {
            true => Ok(()),
            false => Err("No agent is given a command to run on this machine itself.".to_string()),
        }),
        Ability::StartPrograms => unless(cannot_start_programs()),
        Ability::ChooseFolder => unless(CANNOT_CHOOSE_FOLDER.map(|why| dry_core::ui::LANGUAGES[0].say(why))),
        Ability::Terminal => unless(CANNOT_OPEN_TERMINAL.map(|why| dry_core::ui::LANGUAGES[0].say(why))),
        Ability::ShowServedPage => match HAS_PREVIEW {
            true => Ok(()),
            false => Err("The chat has no pane for a served page here.".to_string()),
        },
        Ability::Listen => built(listener().can("en-US")),
        Ability::Speak => built(speaker().can()),
        Ability::RunModels => no_models().map_or(Ok(()), |why| Err(why.said(&dry_core::ui::LANGUAGES[0]))),
    }
}

/// Whether a listener or a speaker is built for this system. One that waits
/// for a permission, a microphone or an app's folder is: what it lacks then
/// is asked for again while the app runs.
#[cfg(test)]
fn built(can: dry_core::voice::Can) -> Result<(), String> {
    use dry_core::voice::{Can, Why};
    match can {
        Can::NotHere(why @ (Why::NotBuilt | Why::NotInThisBrowser)) => Err(why.said(&dry_core::ui::LANGUAGES[0])),
        _ => Ok(()),
    }
}

/// What a `CANNOT_…` of this file says, as `found` says it.
#[cfg(test)]
fn unless(cannot: Option<&str>) -> Result<(), String> {
    cannot.map_or(Ok(()), |why| Err(why.to_string()))
}

/// Whether a host's process is seen here: `dry serve --detached` and
/// `dry quit` find a host by it. This process stands in for one.
#[cfg(all(test, not(any(target_family = "wasm", target_os = "ios"))))]
fn own_host_found() -> Result<(), String> {
    match crate::hosting::local::is_there(std::process::id()) {
        true => Ok(()),
        false => Err("A host in the background could not be found again, or stopped.".to_string()),
    }
}
/// (Never asked: no host serves here.)
#[cfg(all(test, any(target_family = "wasm", target_os = "ios")))]
fn own_host_found() -> Result<(), String> {
    Ok(())
}

/// Whether the person is offered a session in a Linux machine, and one is
/// there to be asked. It is asked for a machine that nobody started, so it
/// has nothing to look at and says so, or that it needs a window first:
/// any answer but `NO_MACHINE` comes from the part that runs them. None is
/// started for this.
#[cfg(test)]
async fn sandbox_found() -> Result<(), String> {
    sandbox()?;
    let embedded = |kind: &dry_core::Record| kind.values.iter().any(|(name, mode)| name == "mode" && mode == "embedded");
    if !crate::sessions::shown::kinds(&dry_core::ui::LANGUAGES[0]).iter().any(embedded) {
        return Err("No session in a Linux machine is offered here.".to_string());
    }
    match in_instance("t-targets", "look", "{}").await {
        Err(why) if why == NO_MACHINE => Err(why),
        _ => Ok(()),
    }
}
