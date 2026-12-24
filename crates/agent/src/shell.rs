//! The shell: how every command that is one line of text is started here.
//! A tool's command (`terminal.rs`), an MCP server (`piped.rs`) and a model
//! that is a program (`program.rs`) all start with `sh -c "<the line>"`,
//! and all ask this file for it, so a system that has no `sh` says so in
//! one sentence instead of failing somewhere inside.
//!
//! `CANNOT_START` is also what decides which tools are offered
//! (`toolbox.rs`): where no command can be started, none is offered, and
//! none is there to be run by a call that names it all the same.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Why no command can be started on this system, when none can. An `sh`
/// that some other program brought to a Windows is not looked for: what a
/// person can do there must not hang on what else is installed.
#[cfg(windows)]
pub const CANNOT_START: Option<&str> = Some("A command is started with `sh` here, which Windows does not have, so none is started on Windows yet.");
#[cfg(target_os = "ios")]
pub const CANNOT_START: Option<&str> = Some("A phone lets an app start no program.");
#[cfg(not(any(windows, target_os = "ios")))]
pub const CANNOT_START: Option<&str> = None;

/// The shell, about to run this one line; nothing has started yet. `Err`
/// is why no command can be started here.
pub fn shell(line: &str) -> Result<Command, String> {
    shell_unless(CANNOT_START, line)
}

/// The same, on a system that cannot for this reason, or can.
fn shell_unless(cannot: Option<&str>, line: &str) -> Result<Command, String> {
    if let Some(why) = cannot {
        return Err(why.to_string());
    }
    let mut shell = Command::new("sh");
    shell.arg("-c").arg(line);
    Ok(shell)
}

/// The files a login shell reads and the history it keeps are the person's own, and many tests start
/// one. Once a test has said so here, every shell this program starts has an empty folder of its own in
/// their place. The app never says it: its shells are the person's.
///
/// ```text
///   a test ─► of_a_test() ─► each shell started here: ZDOTDIR and HISTFILE in a new empty folder
///                       └──► the same two, for a program the test starts that starts shells itself
/// ```
pub fn of_a_test() -> [(&'static str, PathBuf); 2] {
    // (`get_or_init`: made by the first test that comes.)
    TESTS.get_or_init(apart);
    in_place_of_the_persons().unwrap_or_else(|| unreachable!("it was made just now"))
}

fn apart() -> PathBuf {
    std::env::temp_dir().join(format!("dry-test-shells-{}", std::process::id()))
}

static TESTS: OnceLock<PathBuf> = OnceLock::new();
static SHELLS: AtomicUsize = AtomicUsize::new(0);

/// What a shell about to be started gets in place of the person's own; nothing outside a test.
pub(crate) fn in_place_of_the_persons() -> Option<[(&'static str, PathBuf); 2]> {
    // This crate's own tests need not say it.
    #[cfg(test)]
    TESTS.get_or_init(apart);
    let folder = TESTS.get()?.join(SHELLS.fetch_add(1, Ordering::Relaxed).to_string());
    let _ = std::fs::create_dir_all(&folder); // (one that is not there is as good as an empty one)
    let history = folder.join(".zsh_history");
    Some([("ZDOTDIR", folder), ("HISTFILE", history)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_no_command_can_be_started_the_sentence_comes_back_and_nothing_starts() {
        assert_eq!(shell_unless(Some("No shell here."), "echo hi").map(|_| ()), Err("No shell here.".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn where_one_can_the_line_is_run_as_it_is_typed() {
        let said = shell("echo one && echo two").unwrap().output().unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stdout), "one\ntwo\n");
    }

    #[test]
    fn each_shell_of_a_test_has_an_empty_folder_of_its_own_in_place_of_the_persons_files() {
        let [(_, one), (_, history)] = of_a_test();
        let [(_, other), _] = of_a_test();
        assert!(one != other && one.read_dir().unwrap().next().is_none() && history.starts_with(&one));
    }

    /// The system's own file for a Mac's shell makes the history's name anew, from ZDOTDIR.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_login_shell_of_a_test_keeps_its_history_there() {
        let given = of_a_test();
        let said = Command::new("/bin/zsh").args(["-l", "-i", "-c", "echo at:$HISTFILE"]).envs(given.clone()).output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout).into_owned();
        assert!(said.contains(&format!("at:{}", given[1].1.display())), "{said}");
    }
}
