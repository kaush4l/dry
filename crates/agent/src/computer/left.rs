//! left.rs: what a crash left running. The app ends its programs when it ends; one that was killed itself could not.
//! So a file says which run now, and the next app to begin with that file ends those that still do.
//!
//! ```text
//!   a program begins, or ends ─► the file: a line each, `4711 Thu Dec 25 10:11:12 2026`
//!   the app was killed ─► the next one ─► is 4711 a program that began at that very moment? ─► its group is killed
//!                                        └─ no: the number is another program's by now, and is left alone
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use rustix::process::{Pid, Signal};

use super::shell::signal;

/// When the program with this number began, as the system writes it; nothing when there is none.
pub fn began(pid: i32) -> Option<String> {
    // (In one language: the line is compared with one written earlier.)
    let said = Command::new("/bin/ps").args(["-o", "lstart=", "-p", &pid.to_string()]).env("LC_ALL", "C").output().ok()?;
    Some(String::from_utf8_lossy(&said.stdout).trim().to_string()).filter(|began| !began.is_empty())
}

/// Says which run now. One that cannot be written is no reason to run nothing.
pub fn note(path: &Path, groups: &BTreeMap<i32, String>) {
    let lines: String = groups.iter().map(|(pid, began)| format!("{pid} {began}\n")).collect();
    let _ = if lines.is_empty() { std::fs::remove_file(path) } else { std::fs::write(path, lines) };
}

/// Ends each that the file names and that still runs: how many.
pub fn end(path: &Path) -> usize {
    let lines = std::fs::read_to_string(path).unwrap_or_default();
    let left: Vec<Pid> = lines.lines().filter_map(|line| {
        let (pid, then) = line.split_once(' ')?;
        let pid = pid.parse().ok()?;
        Pid::from_raw(pid).filter(|_| began(pid).is_some_and(|now| now == then))
    }).collect();
    left.iter().for_each(|group| signal(*group, Signal::KILL));
    note(path, &BTreeMap::new());
    left.len()
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt;

    use super::*;

    #[test]
    fn what_a_crash_left_is_ended_and_a_number_that_is_another_programs_by_now_is_let_be() {
        let path = std::env::temp_dir().join(format!("dry-left-{}", std::process::id()));
        let sleeps = || Command::new("sleep").arg("300").process_group(0).spawn().unwrap();
        let (mut left, mut other) = (sleeps(), sleeps());
        let number = |child: &std::process::Child| i32::try_from(child.id()).unwrap();
        let groups = BTreeMap::from([(number(&left), began(number(&left)).unwrap()), (number(&other), "Mon Jan  1 00:00:00 2024".to_string())]);
        note(&path, &groups);
        assert_eq!(end(&path), 1);
        assert!(!left.wait().unwrap().success());
        assert!(other.try_wait().unwrap().is_none(), "it began at another time, so it is not ours");
        other.kill().unwrap();
        other.wait().unwrap();
        assert!(!path.exists());
        assert_eq!(end(&path), 0);
    }
}
