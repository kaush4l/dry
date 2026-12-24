//! The prompt of the shell in the app's own Linux machine: which file it
//! is read from, and what the machine is given. The core reads the file and
//! writes it in the shell's language (`dry_core::ui::prompt`).
//!
//! ```text
//!   ui/prompt.md (the app's own) ─┐
//!   state/prompt.md (yours) ──────┴─► one of the two, whole ─► profile ─► open(…) ─► /etc/profile.d in the machine
//! ```
//!
//! Yours takes the place of the app's own, and is not laid over it as a
//! keys file is: the order of the parts is what a prompt is, and two orders
//! do not mix. It is read again each time a terminal opens. One with a
//! mistake is left out whole, and each mistake is said among the notices.
//!
//! Only the machine's shell is given one. A terminal of this computer runs
//! the person's own shell, with their own prompt.

use dry_core::ui::prompt::{self, Part};

use crate::state;
use crate::store::Store;

/// The name the person's own prompt is kept as, in the state: `state/prompt.md`.
pub const FILE: &str = "prompt.md";

/// The parts in use: the person's, kept in `store`, or the app's own. What
/// is wrong with the person's goes in `notes`.
pub fn in_use(store: &dyn Store, notes: &mut Vec<String>) -> Vec<Part> {
    let yours = match state::read_text(store, FILE) {
        Ok(Some(text)) => prompt::read(FILE, &text).map(Some),
        Ok(None) => Ok(None),
        Err(problem) => Err(vec![problem]),
    };
    let yours = yours.unwrap_or_else(|problems| {
        notes.extend(problems);
        None
    });
    yours.unwrap_or_else(dry_core::ui::shipped_prompt)
}

/// What the machine's shell reads as it starts, so it shows the prompt in
/// use. (The mistakes in the person's file are said where the state is read.)
#[cfg_attr(not(any(test, target_family = "wasm", target_os = "macos")), allow(dead_code))]
pub fn profile(store: &dyn Store) -> String {
    let minutes_east = chrono::Local::now().offset().local_minus_utc() / 60;
    prompt::profile(&in_use(store, &mut Vec::new()), minutes_east)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::store::Database;
    use dry_core::ui::prompt::Shows;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// An empty folder of one test's own.
    fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("dry-prompt-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        folder
    }

    /// What a prompt of the branch and `>` shows in this folder, once the
    /// shell has run `first`; nothing when it is not there within seconds.
    /// (`dash` expands words as the machine's own shell does. `sh` on a Mac
    /// is a bash too old to read these.)
    fn shown(folder: &Path, first: &str) -> Option<String> {
        let store = Database::in_memory();
        store.write_bytes(FILE, b"Mine.\n\n## prompt\n- branch\n- text: >\n").unwrap();
        let script = format!("{}\n{first}\neval \"printf %s \\\"$PS1\\\"\"", profile(&store));
        // (A group of its own: a `$(...)` that hangs is a process below the shell.)
        let mut shell = Command::new("/bin/dash").args(["-c", &script]).current_dir(folder).stdout(Stdio::piped()).process_group(0).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while shell.try_wait().unwrap().is_none() {
            if Instant::now() > deadline {
                let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", shell.id())]).status();
                let _ = shell.wait();
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(String::from_utf8(shell.wait_with_output().unwrap().stdout).unwrap())
    }

    #[test]
    fn the_prompt_shows_the_branch_from_any_folder_below_it() {
        let folder = folder("branch");
        std::fs::write(folder.join(".git/HEAD"), "ref: refs/heads/demo\n").unwrap();
        std::fs::create_dir_all(folder.join("a/b")).unwrap();
        assert_eq!(shown(&folder, "").as_deref(), Some("demo > "));
        assert_eq!(shown(&folder, "cd a/b").as_deref(), Some("demo > "));
        assert_eq!(shown(&folder, "cd /").as_deref(), Some("> "));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_prompt_appears_when_pwd_is_no_folders_path() {
        let folder = folder("pwd");
        for first in ["PWD=hunter2", "PWD=a/b", "PWD=", "unset PWD"] {
            assert_eq!(shown(&folder, first).as_deref(), Some("> "), "{first}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_prompt_appears_in_a_repository_whose_head_never_ends() {
        let folder = folder("head");
        let head = folder.join(".git/HEAD");
        assert!(Command::new("mkfifo").arg(&head).status().unwrap().success());
        assert_eq!(shown(&folder, "").as_deref(), Some("> "), "a pipe nobody writes to");
        std::fs::remove_file(&head).unwrap();
        std::os::unix::fs::symlink("/dev/zero", &head).unwrap();
        assert_eq!(shown(&folder, "").as_deref(), Some("> "), "a device that gives bytes for ever");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_persons_prompt_takes_the_place_of_the_apps_and_a_wrong_one_is_left_out_and_said() {
        let store = Database::in_memory();
        let mut notes = Vec::new();
        assert_eq!(in_use(&store, &mut notes), dry_core::ui::shipped_prompt());

        store.write_bytes(FILE, b"Mine.\n\n## prompt\n- time\n- text: >\n").unwrap();
        let shows: Vec<Shows> = in_use(&store, &mut notes).into_iter().map(|part| part.shows).collect();
        assert_eq!(shows, [Shows::Time, Shows::Text(">".into())]);
        assert!(profile(&store).ends_with(" > '\nexport PS1\n"), "{}", profile(&store));
        assert_eq!(notes, Vec::<String>::new());

        store.write_bytes(FILE, b"Mine.\n\n## prompt\n- folder\n- weather\n").unwrap();
        assert_eq!(in_use(&store, &mut notes), dry_core::ui::shipped_prompt());
        assert_eq!(notes, ["prompt.md, line 5: `weather` is not a part of a prompt (folder, branch, exit-code, time, text)"]);
        assert!(state::load(&store, &[]).notes.contains(&notes[0]), "the person is told");
    }
}
