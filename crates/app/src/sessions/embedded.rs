//! Embedded: a session whose terminal is a shell in a Linux machine of its
//! own, kept inside the page (unkernel: Linux compiled to wasm). The page's
//! JavaScript runs that machine, and `web/sessions.rs` talks to it. This
//! file is the part of that with no JavaScript in it: what such a session
//! may run and where, what one look at its terminal passes on, and what its
//! document says once the machine reports an end. Plain data in and out,
//! so it is tried on a computer, where no page is.
//!
//! ```text
//!   terminals.rs (the screen)              one look (`step`)              the page's kernel
//!   wanted(id) ──── another size than the program was told ──► Pass.resize ──► resize, once
//!   take_waiting(id) ──── what was typed, in order ──────────► Pass.typed ───► type
//!
//!   the kernel says how its program ended ──► `ended` ──► what the session's document keeps
//! ```
//!
//! It mirrors `pump.rs`, the desktop's: there a thread asks a machine round
//! after round; here nobody asks. The page calls back when the program
//! wrote, and a look is taken when a key is typed (`terminals::send`), so
//! there is no round and no wait.

use dry_core::machine::Ended;
use dry_core::session_kind::{Program, SessionKind};

use super::State;

// (`cfg_attr(not(wasm), allow(dead_code))`, below: called only in a
// browser page, and compiled everywhere so its tests run on a computer.)

/// The folder a shell starts in inside its machine: the home of the user
/// the machine's programs run as (the kernel's own choice, `user`).
pub const HOME: &str = "/home/user";

/// What a session's document says when the page has no kernel to call at
/// all: the app's files were served without it.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub const NO_KERNEL: &str = "The Linux machine is not part of this page: it was served without its unkernel folder. Reload the page; if this stays, build the app again with trunk, which puts the folder beside it.";

/// What a session's document says when it was kept by an app on a
/// computer, and a page is asked to start it.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub const NOT_OF_A_PAGE: &str = "This session ran on a computer. A browser page starts only sessions in a Linux machine of its own: start a new one here.";

/// Whether a session of this kind can run in a page's own Linux machine,
/// or why not. Only the machine's own shell can, for now: any other
/// program would have to be installed inside the machine first, and
/// `claude` and `codex` need the network, which the machine does not have.
pub fn can_run(kind: &SessionKind) -> Result<(), String> {
    match &kind.start {
        Program::LoginShell => Ok(()),
        Program::Command(_) => Err(format!(
            "{}: only the shell runs in a browser page yet. Its Linux machine reaches no network and has no {} inside it; on a computer, {} runs as it is.",
            kind.name, kind.name, kind.name
        )),
    }
}

/// The folder an embedded session starts in: always its machine's home.
/// One written by the person is refused: their folders are not in the
/// machine, and a path inside it cannot be checked before it runs.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn folder(typed: Option<&str>) -> Result<String, String> {
    match typed.map(str::trim).filter(|typed| !typed.is_empty()) {
        None => Ok(HOME.to_string()),
        Some(typed) => Err(format!("{typed:?}: a session in a browser page starts in its Linux machine's own home folder, {HOME}, and reaches none of yours: leave the folder out.")),
    }
}

/// What one look at a terminal that runs finds to pass on to its program.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pass {
    /// Another size than the program was told: its columns, its lines.
    pub resize: Option<(u16, u16)>,
    /// What was typed since the last look, in the order it came.
    pub typed: Vec<u8>,
}

/// One look: a size the program was not told is passed on, and from now on
/// it is the size told, so it is passed once; then everything that waited
/// to be typed. `told` is the size the program was opened with, then each
/// one passed on; `wanted` is what the window has room for (`None`: the
/// screen is gone), and `waiting` what `terminals::take_waiting` gave.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn step(told: &mut (usize, usize), wanted: Option<(usize, usize)>, waiting: Vec<u8>) -> Pass {
    let resize = wanted.filter(|wanted| wanted != told).map(|wanted| {
        *told = wanted;
        (cells(wanted.0), cells(wanted.1))
    });
    Pass { resize, typed: waiting }
}

/// A screen's count of cells as the kernel takes it. (A screen is at most
/// 1000 across, so nothing is cut.)
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

/// What a session's document says once the kernel reports how its program
/// ended: `how` is the kernel's own word for it, and `number` the exit
/// code that goes with "exit".
///
/// | the kernel says | means | the document says |
/// |---|---|---|
/// | `exit`, 3 | the program ended by itself | ended, with exit code 3 |
/// | `signal` | a signal ended it (`kill`, a crash) | ended by a signal |
/// | `taken` | another tab of the browser runs the machine from now on | failed, and how to have it back |
/// | `closed`, `lost`, anything else | the machine went from under it | closed |
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn ended(how: &str, number: i32) -> State {
    match how {
        "exit" => State::Ended(Ended::Code(number)),
        "signal" => State::Ended(Ended::Signal),
        "taken" => State::Failed(IN_ANOTHER_TAB.to_string()),
        _ => State::Closed,
    }
}

/// How a session of a page stands while another tab of the same browser
/// runs its machine: one disk is written by one machine at a time.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub const IN_ANOTHER_TAB: &str = "Another tab of this browser runs the instance, and only one tab can.";

/// What a session's document says when its machine did not start, from
/// what the page's JavaScript said went wrong.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn did_not_start(why: &str) -> String {
    format!("Its Linux machine did not start: {}. Open it again to try once more.", why.trim().trim_end_matches('.'))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::sessions::kind;

    #[test]
    fn what_was_typed_is_passed_on_in_order_and_once() {
        let mut told = (80, 24);
        assert_eq!(step(&mut told, Some((80, 24)), b"echo hi\r".to_vec()), Pass { resize: None, typed: b"echo hi\r".to_vec() });
        // Nothing waits: nothing is passed.
        assert_eq!(step(&mut told, Some((80, 24)), Vec::new()), Pass::default());
        assert_eq!(told, (80, 24));
    }

    #[test]
    fn a_new_size_is_passed_on_once() {
        let mut told = (80, 24);
        // The size it was opened with is not told again.
        assert_eq!(step(&mut told, Some((80, 24)), Vec::new()).resize, None);
        assert_eq!(step(&mut told, Some((100, 30)), Vec::new()).resize, Some((100, 30)));
        assert_eq!(told, (100, 30));
        assert_eq!(step(&mut told, Some((100, 30)), Vec::new()).resize, None);
        // Back to the first size is another size again.
        assert_eq!(step(&mut told, Some((80, 24)), b"x".to_vec()), Pass { resize: Some((80, 24)), typed: b"x".to_vec() });
    }

    #[test]
    fn a_screen_that_is_gone_wants_no_size() {
        let mut told = (80, 24);
        assert_eq!(step(&mut told, None, Vec::new()), Pass::default());
        assert_eq!(told, (80, 24));
    }

    #[test]
    fn how_the_kernel_says_a_program_ended_is_what_the_document_keeps() {
        assert_eq!(ended("exit", 0), State::Ended(Ended::Code(0)));
        assert_eq!(ended("exit", 127), State::Ended(Ended::Code(127)));
        // A signal's number is the kernel's own, and not kept.
        assert_eq!(ended("signal", 9), State::Ended(Ended::Signal));
        // The machine stopped under it, or its connection was lost.
        assert_eq!(ended("closed", 0), State::Closed);
        assert_eq!(ended("lost", 0), State::Closed);
        assert_eq!(ended("", 0), State::Closed);
    }

    #[test]
    fn only_the_shell_runs_in_a_page_and_the_refusal_says_why() {
        assert_eq!(can_run(&kind("shell").unwrap()), Ok(()));
        let refused = can_run(&kind("claude").unwrap()).unwrap_err();
        assert!(refused.starts_with("claude: only the shell runs in a browser page yet."), "{refused}");
        assert!(refused.contains("no network"), "{refused}");
        assert!(can_run(&kind("codex").unwrap()).is_err());
    }

    #[test]
    fn an_embedded_session_starts_in_its_machines_home_and_a_folder_of_yours_is_refused() {
        assert_eq!(folder(None), Ok("/home/user".to_string()));
        assert_eq!(folder(Some("  ")), Ok("/home/user".to_string()));
        let refused = folder(Some("~/notes")).unwrap_err();
        assert!(refused.starts_with("\"~/notes\": a session in a browser page starts in its Linux machine's own home folder, /home/user"), "{refused}");
    }

    #[test]
    fn a_machine_that_did_not_start_says_why_and_what_to_do() {
        assert_eq!(did_not_start("Failed to fetch."), "Its Linux machine did not start: Failed to fetch. Open it again to try once more.");
        assert!(NO_KERNEL.contains("Reload the page"));
    }
}
