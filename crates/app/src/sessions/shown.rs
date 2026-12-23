//! What a page shows of the sessions: the documents turned into the
//! records the app's own objects hold. Words only; nothing here reads a
//! terminal or starts a program.
//!
//! | object          | records                              | from      |
//! |-----------------|--------------------------------------|-----------|
//! | `sessions`      | one line per session                 | `lines`   |
//! | `session`       | the open one, with its terminal      | `open`    |
//! | `session-kinds` | one button per kind to start         | `kinds`   |
//! | `session-place` | where one started here runs          | `place`   |
//! | `kernels`       | one line per Linux machine of a page | `kernels` |
//!
//! The object `running` lists the sessions too, with the instances
//! (`running.rs`): it reads `sessions`, `open` and `rang` from here.
//!
//! A record's id is the session's id, which is also its screen's id in
//! `terminals`: so `- terminal: {id}` in a component shows its terminal.
//! A kernel's id is its session's, or its instance's.

use dry_core::Record;
use dry_core::machine::{Ended, Mode};
use dry_core::session_kind::Program;

use super::kernels::Kernel;
use super::{Session, State, documents};
use crate::host;
use crate::store::Store;

/// The sessions as the pages show them: all of them, and which is open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Every session kept, oldest first.
    pub sessions: Vec<Session>,
    /// The id of the one the server page shows, when one is picked.
    pub open: Option<String>,
    /// The Linux machines a browser page runs now, the sessions' and the
    /// instances', with what each uses. None anywhere else.
    pub kernels: Vec<Kernel>,
    /// The ids of the terminals whose program rang the bell since the
    /// person last looked at them or typed into them (`terminals::rung`):
    /// the one sign a session gives that it waits for the person
    /// (`running.rs`). Only of terminals this app has open: none is known
    /// of a session another program runs.
    pub rang: Vec<String>,
}

impl Shown {
    /// The sessions kept in `store`, with `open` the one the view names,
    /// and the kernels the app runs now. A session that cannot be read is
    /// said in `notes`.
    pub fn read(store: &dyn Store, open: Option<&str>, notes: &mut Vec<String>) -> Shown {
        Shown { sessions: documents::all(store, notes), open: open.map(str::to_string), kernels: host::kernels(), rang: crate::terminals::rung() }
    }
}

/// How a session stands, in words.
pub fn state(state: &State) -> String {
    match state {
        State::Asked => "Starting".to_string(),
        State::Running => "Running".to_string(),
        State::Ended(Ended::Code(0)) => "Ended".to_string(),
        State::Ended(Ended::Code(code)) => format!("Ended with exit code {code}"),
        State::Ended(Ended::Signal) => "Ended by a signal".to_string(),
        State::Ended(Ended::Stopped) => "Stopped by you".to_string(),
        State::Failed(why) => format!("Could not start: {why}"),
        State::Closed => "Ended when the app was closed".to_string(),
    }
}

/// How a session stands, in words, with what its mode changes: a session
/// in a page waits for its Linux machine to start, which takes a moment
/// the first time; and its machine lives only as long as the page, while
/// the disk it keeps its changes on stays.
pub fn stands(session: &Session) -> String {
    match (session.mode, &session.state) {
        (_, State::Failed(why)) if super::is_in_another_tab(session) => why.clone(),
        (Mode::Embedded, State::Asked) => "Starting its Linux machine".to_string(),
        (Mode::Embedded, State::Closed) => "Ended with the page: a reload ends its Linux machine. Started again, it gets a new one, on the disk it had".to_string(),
        (_, state) => self::state(state),
    }
}

/// Where a session's program runs, in a few words.
pub fn mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Native => "On this computer",
        Mode::Embedded => IN_A_MACHINE,
        Mode::Connect => "On another dry",
    }
}

/// What a kind's program is, in words: its command, or the login shell,
/// which in a page is the shell of the page's own Linux machine.
fn program(program: &Program, mode: Mode) -> String {
    match (program, mode) {
        (Program::LoginShell, Mode::Embedded) => "a Linux shell inside this page".to_string(),
        (Program::LoginShell, _) => "your login shell".to_string(),
        (Program::Command(words), _) => words.join(" "),
    }
}

/// What a session runs, in words.
fn runs(session: &Session) -> String {
    match super::kind(&session.kind) {
        Ok(kind) => program(&kind.start, session.mode),
        Err(_) => format!("{}, a kind this app no longer has", session.kind),
    }
}

/// What a session runs and where, in one line.
fn about(session: &Session) -> String {
    format!("{}, in {}", runs(session), session.folder)
}

/// The words of a session's buttons: `open` (opening an ended one starts
/// it again), and `stop` while its program runs, else nothing, so the
/// button shows only then.
fn buttons(session: &Session) -> (&'static str, &'static str) {
    match session.state.alive() {
        true => ("Open", "Stop"),
        false if super::is_in_another_tab(session) => ("Use it here", ""),
        false => ("Start again", ""),
    }
}

/// What the Linux machine of a session in a page uses, while it has one
/// that was asked: nothing otherwise, so the line shows it only then. Its
/// memory, then what its disk keeps when it has one, then what it may
/// fetch when its network is on (one with no network says nothing more:
/// that is how every machine starts).
fn uses(session: &Session, kernels: &[Kernel]) -> String {
    let own = kernels.iter().find(|kernel| session.mode == Mode::Embedded && session.state.alive() && kernel.id == session.id);
    let said = |kernel: &Kernel| {
        let network = if kernel.network { super::kernels::network(kernel) } else { String::new() };
        let parts = [super::kernels::memory(kernel), super::kernels::disk(kernel), network];
        format!("Its Linux machine: {}", parts.iter().filter(|part| !part.is_empty()).map(String::as_str).collect::<Vec<_>>().join("; "))
    };
    own.map(said).unwrap_or_default()
}

/// Every session, a line each: what it is, what it runs and where, how it
/// stands, its mode, what its kernel uses, and its buttons' words.
pub fn lines(shown: &Shown) -> Vec<Record> {
    let line = |session: &Session| {
        let (open, stop) = buttons(session);
        record(
            &session.id,
            &[
                ("name", &session.name()),
                ("kind", &session.kind),
                ("runs", &runs(session)),
                ("folder", &session.folder),
                ("about", &about(session)),
                ("state", &stands(session)),
                ("mode", mode(session.mode)),
                ("uses", &uses(session, &shown.kernels)),
                ("open", open),
                ("stop", stop),
            ],
        )
    };
    // (connect mode, step 5: this file's one addition, here and in `open`
    // below.) A session that runs on another dry says where, and how its
    // link stands while that is more than its document says (`far.rs`).
    shown.sessions.iter().map(|session| super::far::said(session, line(session))).collect()
}

/// The open session, while it is there: none, and the page says so.
pub fn open(shown: &Shown) -> Vec<Record> {
    let open = shown.open.as_deref().and_then(|id| shown.sessions.iter().find(|session| session.id == id));
    let panel = |session: &Session| {
        let (_, stop) = buttons(session);
        record(
            &session.id,
            &[("name", &session.name()), ("runs", &runs(session)), ("folder", &session.folder), ("about", &about(session)), ("state", &stands(session)), ("stop", stop)],
        )
    };
    open.map(|session| super::far::said(session, panel(session))).into_iter().collect()
}

/// Where a session in the embedded mode runs, in a few words: a page's own
/// Linux machine in a browser, one of the app's own on a computer.
const IN_A_MACHINE: &str = if cfg!(target_family = "wasm") { "In this page" } else { "In a Linux machine" };

/// The kinds there are to start here, a button each: those that can run
/// in the mode sessions have here, and none where no terminal can be
/// started, so the page says why instead. On a Mac, after them, those
/// that can also run in a Linux machine of the app's own (`kernel_host/`).
pub fn kinds() -> Vec<Record> {
    if host::CANNOT_OPEN_TERMINAL.is_some() {
        return Vec::new();
    }
    match host::MODE {
        Mode::Native if cfg!(target_os = "macos") => [kinds_in(Mode::Embedded), kinds_in(Mode::Native)].concat(),
        mode => kinds_in(mode),
    }
}

/// The kinds offered beside the sessions there are: none where there is
/// only ever one instance, once it is there.
pub fn offered(shown: &Shown) -> Vec<Record> {
    match host::ONE_INSTANCE && !shown.sessions.is_empty() {
        true => Vec::new(),
        false => kinds(),
    }
}

/// The kinds that can run in `mode`, a button each: every one on a
/// computer; in a Linux machine of its own the shell alone, which is what
/// a new instance is. Each names that mode, as a session's document does.
fn kinds_in(mode: Mode) -> Vec<Record> {
    let kind = |kind: dry_core::session_kind::SessionKind| {
        let name = if mode == Mode::Embedded { super::INSTANCE } else { &kind.name };
        record(name, &[("name", name), ("kind", &kind.name), ("mode", &named(mode)), ("about", &kind.about), ("runs", &program(&kind.start, mode))])
    };
    super::kinds().into_iter().filter(|kind| super::can_run(kind, mode).is_ok()).map(kind).collect()
}

/// A mode's name as a session's document writes it ("native", "embedded"):
/// what `start_session` reads back.
pub fn named(mode: Mode) -> String {
    serde_json::to_value(mode).ok().and_then(|name| name.as_str().map(str::to_string)).unwrap_or_default()
}

/// Where a session started here runs, in one sentence: there is one.
pub fn place() -> Vec<Record> {
    vec![record("session-place", &[("here", host::WHERE_A_SESSION_RUNS)])]
}

/// The Linux machines a page runs, a line each: whose it is, what it
/// uses, what its disk keeps, and what it may reach. One with a session in
/// the page by its id is that session's; any other is an instance's, made
/// by the first command its model ran.
pub fn kernels(shown: &Shown) -> Vec<Record> {
    let line = |kernel: &Kernel| {
        let session = shown.sessions.iter().find(|session| session.mode == Mode::Embedded && session.id == kernel.id);
        let belongs = match session {
            Some(session) => format!("The Linux machine of the session {}", session.name()),
            None => format!("The Linux machine of the instance {}", kernel.id),
        };
        record(&kernel.id, &[("belongs", &belongs), ("memory", &super::kernels::memory(kernel)), ("disk", &super::kernels::disk(kernel)), ("network", &super::kernels::network(kernel))])
    };
    shown.kernels.iter().map(line).collect()
}

/// A record with these values; a blank one is left out, as a value not given.
fn record(id: &str, values: &[(&str, &str)]) -> Record {
    let kept = values.iter().filter(|(_, words)| !words.trim().is_empty()).map(|(name, words)| (name.to_string(), words.to_string()));
    Record { id: id.to_string(), values: kept.collect() }
}

/// Sessions as a person would have them part way through a day, the first
/// one open: what `dry --check` draws the server page with, and what the
/// test of the app's own objects fills them from. No program is behind
/// them, so the open one's terminal says none is open. The last session
/// and the two kernels are a browser page's, which no computer has: they
/// are here so the check measures what a page shows too.
// (The browser draws its own state, and has no `--check`.)
#[cfg(not(target_family = "wasm"))]
pub fn sample() -> Shown {
    let session = |number: u32, kind: &str, mode: Mode, folder: &str, state: State| Session {
        id: format!("{kind}-{number}"),
        number,
        kind: kind.to_string(),
        mode,
        folder: folder.to_string(),
        ran: true,
        state,
    };
    let sessions = vec![
        session(1, "shell", Mode::Native, "/Users/ada", State::Running),
        session(2, "claude", Mode::Native, "/Users/ada/projects/a-folder-with-a-long-name/notes", State::Ended(Ended::Code(1))),
        session(3, "codex", Mode::Native, "/Users/ada/projects/site", State::Failed("\"/Users/ada/projects/site\": there is no folder there.".to_string())),
        session(4, "shell", Mode::Embedded, super::embedded::HOME, State::Running),
    ];
    let kernels = vec![Kernel { id: "shell-4".to_string(), used: Some(41), limit: Some(2048), ..Kernel::default() }, Kernel { id: "helper-1".to_string(), used: None, limit: Some(2048), ..Kernel::default() }];
    Shown { sessions, open: Some("shell-1".to_string()), kernels, rang: Vec::new() }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    fn words<'a>(record: &'a Record, name: &str) -> &'a str {
        record.values.iter().find(|(known, _)| known == name).map_or("", |(_, words)| words.as_str())
    }

    #[test]
    fn a_mac_offers_an_instance_first_and_then_what_runs_on_itself() {
        let offered: Vec<(String, String, String)> = kinds().iter().map(|kind| (kind.id.clone(), words(kind, "kind").to_string(), words(kind, "mode").to_string())).collect();
        let instance = ("instance".to_string(), "shell".to_string(), "embedded".to_string());
        assert_eq!(offered.contains(&instance), cfg!(target_os = "macos"));
        if cfg!(target_os = "macos") {
            assert_eq!(offered[..2], [instance, ("shell".to_string(), "shell".to_string(), "native".to_string())]);
        }
    }

    #[test]
    fn a_line_says_what_a_session_runs_where_and_how_it_stands() {
        let lines = lines(&sample());
        let said: Vec<(&str, &str, &str, &str)> = lines.iter().map(|line| (line.id.as_str(), words(line, "name"), words(line, "runs"), words(line, "state"))).collect();
        assert_eq!(
            said,
            [
                ("shell-1", "shell 1", "your login shell", "Running"),
                ("claude-2", "claude 2", "claude", "Ended with exit code 1"),
                ("codex-3", "codex 3", "codex", "Could not start: \"/Users/ada/projects/site\": there is no folder there."),
                ("shell-4", "instance 4", "a Linux shell inside this page", "Running"),
            ]
        );
        assert_eq!((words(&lines[0], "folder"), words(&lines[0], "about")), ("/Users/ada", "your login shell, in /Users/ada"));
        // A running one is opened and can be stopped; an ended one is started again.
        assert_eq!((words(&lines[0], "open"), words(&lines[0], "stop")), ("Open", "Stop"));
        assert_eq!((words(&lines[1], "open"), words(&lines[1], "stop")), ("Start again", ""));
    }

    #[test]
    fn a_line_says_its_mode_and_what_its_kernel_uses_while_it_runs_in_a_page() {
        let mut shown = sample();
        let said = |shown: &Shown| lines(shown).iter().map(|line| (words(line, "mode").to_string(), words(line, "uses").to_string())).collect::<Vec<_>>();
        let here = ("On this computer".to_string(), String::new());
        assert_eq!(said(&shown), [here.clone(), here.clone(), here.clone(), (IN_A_MACHINE.to_string(), "Its Linux machine: 41 MB in use, of at most 2048 MB".to_string())]);
        assert_eq!(words(&lines(&shown)[3], "about"), "a Linux shell inside this page, in /home/user");
        // Ended, it has no kernel to speak of, even if one is still listed.
        shown.sessions[3].state = State::Ended(Ended::Code(0));
        assert_eq!(said(&shown)[3], (IN_A_MACHINE.to_string(), String::new()));
        // A kernel by a native session's id is not that session's.
        shown.kernels[0].id = "shell-1".to_string();
        assert_eq!(said(&shown)[0], here);
        assert_eq!(mode(Mode::Connect), "On another dry");
    }

    #[test]
    fn a_session_in_a_page_says_its_machine_starts_and_that_a_reload_ended_it() {
        let mut shown = sample();
        let stands = |shown: &Shown, at: usize| words(&lines(shown)[at], "state").to_string();
        for at in [0, 3] {
            shown.sessions[at].state = State::Asked;
        }
        assert_eq!((stands(&shown, 0), stands(&shown, 3)), ("Starting".to_string(), "Starting its Linux machine".to_string()));
        for at in [0, 3] {
            shown.sessions[at].state = State::Closed;
        }
        assert_eq!(stands(&shown, 0), "Ended when the app was closed");
        assert_eq!(stands(&shown, 3), "Ended with the page: a reload ends its Linux machine. Started again, it gets a new one, on the disk it had");
        // The open one's panel says the same.
        shown.open = Some("shell-4".to_string());
        assert_eq!(words(&open(&shown)[0], "state"), stands(&shown, 3));
    }

    #[test]
    fn every_kernel_is_listed_with_whose_it_is_and_what_it_uses() {
        let listed = kernels(&sample());
        let said: Vec<(&str, &str, &str)> = listed.iter().map(|line| (line.id.as_str(), words(line, "belongs"), words(line, "memory"))).collect();
        assert_eq!(
            said,
            [
                ("shell-4", "The Linux machine of the session instance 4", "41 MB in use, of at most 2048 MB"),
                ("helper-1", "The Linux machine of the instance helper-1", "At most 2048 MB; how much is in use is not known yet"),
            ]
        );
        assert!(kernels(&Shown::default()).is_empty());
    }

    #[test]
    fn a_machine_with_a_disk_and_a_network_says_what_it_keeps_and_what_it_fetched() {
        let mut shown = sample();
        // With no disk and no network, a line is as it always was; its network is said as off.
        assert_eq!((words(&kernels(&shown)[0], "disk"), words(&kernels(&shown)[0], "network")), ("", "No network"));
        shown.kernels[0].disk = Some(52);
        shown.kernels[0].network = true;
        shown.kernels[0].reach = Some(super::super::kernels::Reach { down: 16_300_000, up: 12_000, refused: vec![("example.com".to_string(), 2)] });
        let line = &kernels(&shown)[0];
        assert_eq!(words(line, "disk"), "52 MB kept on its disk");
        assert_eq!(words(line, "network"), "May fetch from the hosts on your list: 16.3 MB fetched, 0.0 MB sent; refused: example.com (2)");
        assert_eq!(
            words(&lines(&shown)[3], "uses"),
            "Its Linux machine: 41 MB in use, of at most 2048 MB; 52 MB kept on its disk; May fetch from the hosts on your list: 16.3 MB fetched, 0.0 MB sent; refused: example.com (2)"
        );
        // Its network switched off again: the line says its memory and its disk.
        shown.kernels[0].network = false;
        assert_eq!(words(&lines(&shown)[3], "uses"), "Its Linux machine: 41 MB in use, of at most 2048 MB; 52 MB kept on its disk");
    }

    #[test]
    fn every_state_has_its_words() {
        let said = [State::Asked, State::Running, State::Ended(Ended::Code(0)), State::Ended(Ended::Signal), State::Ended(Ended::Stopped), State::Closed].map(|one| state(&one));
        assert_eq!(said, ["Starting", "Running", "Ended", "Ended by a signal", "Stopped by you", "Ended when the app was closed"]);
    }

    #[test]
    fn the_open_session_is_shown_while_it_is_there() {
        let mut shown = sample();
        let panel = open(&shown);
        assert_eq!(panel.iter().map(|record| record.id.as_str()).collect::<Vec<_>>(), ["shell-1"]);
        assert_eq!((words(&panel[0], "name"), words(&panel[0], "stop")), ("shell 1", "Stop"));
        // One that was removed, or none picked: nothing, and the page says so.
        shown.open = Some("shell-9".to_string());
        assert!(open(&shown).is_empty());
        shown.open = None;
        assert!(open(&shown).is_empty());
    }

    #[test]
    fn a_computer_offers_every_kind_there_is() {
        let offered = kinds_in(Mode::Native);
        assert_eq!(offered.iter().map(|kind| kind.id.as_str()).collect::<Vec<_>>(), ["shell", "claude", "codex"]);
        assert!(offered.iter().all(|kind| words(kind, "mode") == "native"));
        assert_eq!(words(&offered[0], "runs"), "your login shell");
        assert!(!words(&offered[1], "about").is_empty());
        assert!(words(&place()[0], "here").contains("on this computer, as you, in your home folder."));
    }

    #[test]
    fn a_page_offers_an_instance_alone_which_is_a_linux_shell() {
        let offered = kinds_in(Mode::Embedded);
        assert_eq!(offered.iter().map(|kind| kind.id.as_str()).collect::<Vec<_>>(), ["instance"]);
        assert_eq!(words(&offered[0], "kind"), "shell");
        assert_eq!(words(&offered[0], "runs"), "a Linux shell inside this page");
        assert!(kinds_in(Mode::Connect).is_empty());
    }
}
