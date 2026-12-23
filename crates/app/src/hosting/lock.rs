//! The lock: who runs a state folder. One host does, and holds the folder's
//! `running.lock` for as long as it runs; whoever comes second is told who
//! holds it, and runs nothing: a command an instance was allowed once would
//! otherwise run twice, and a session would get two terminals.
//!
//! ```text
//!   take(folder) ──► the file, locked, with this process's id written in it
//!                └─► Held { pid, port }: another host has it, and answers this machine on that port
//! ```
//!
//! The lock is the operating system's, on the open file: it is let go when
//! the file is dropped, and when the process ends, however it ends. So a
//! host that crashed never leaves a folder that cannot be run again. The
//! process id in the file is only said; nothing is decided from it.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// The file one host holds while it runs a state folder.
const LOCK: &str = "running.lock";

/// Another process is the host of the folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    /// Its process id, as it wrote it; 0 when that could not be read.
    pub pid: u32,
    /// The port its network server answers this machine on, as its own
    /// file says (`local.rs`); 0 while it has written none (it has not
    /// looked yet, or its server did not start).
    pub port: u16,
}

impl Held {
    /// Who holds the folder, in a sentence for whoever came second.
    pub fn sentence(&self, folder: &Path) -> String {
        let who = match (self.pid, self.port) {
            (0, _) => "a process that has not said which it is".to_string(),
            (pid, 0) => format!("process {pid}"),
            (pid, port) => format!("process {pid}, on port {port}"),
        };
        format!("A host already runs the state in {}: {who}.", folder.display())
    }
}

/// Why a host did not start.
#[derive(Debug, PartialEq)]
pub enum NotStarted {
    /// Another host runs the folder: this one would only run things twice.
    Held(Held),
    /// The folder, its lock or the host's thread could not be made, and why.
    Failed(String),
}

/// The state folder's lock, when no other host holds it.
pub fn take(folder: &Path) -> Result<File, NotStarted> {
    let failed = |what: &Path, problem: std::io::Error| NotStarted::Failed(format!("{}: {problem}", what.display()));
    std::fs::create_dir_all(folder).map_err(|problem| failed(folder, problem))?;
    let path = folder.join(LOCK);
    // (Opened without emptying it: the id of a host that holds it is in it.)
    let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path).map_err(|problem| failed(&path, problem))?;
    // (`try_lock`: the operating system's lock on the file, for this open
    // file alone; refused at once while another open file holds it.)
    match file.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            let pid = holder(&mut file);
            return Err(NotStarted::Held(Held { pid, port: port_of(folder, pid) }));
        }
        Err(TryLockError::Error(problem)) => return Err(failed(&path, problem)),
    }
    // Said for the next that asks. Not being able to say it stops nothing.
    let _ = file.set_len(0).and_then(|()| file.seek(SeekFrom::Start(0))).and_then(|_| writeln!(file, "{}", std::process::id())).and_then(|()| file.flush());
    Ok(file)
}

/// The process id written in the lock file; 0 when none can be read (the
/// holder is writing it in this very moment).
fn holder(file: &mut File) -> u32 {
    let mut written = String::new();
    let _ = file.read_to_string(&mut written);
    written.trim().parse().unwrap_or(0)
}

/// The port the holder says it answers on: the one in the host's file,
/// when that file is this holder's; else 0.
#[cfg(not(target_os = "ios"))]
fn port_of(folder: &Path, pid: u32) -> u16 {
    let written = super::local::read(folder).ok().flatten();
    written.filter(|reached| reached.pid == pid).map_or(0, |reached| reached.port)
}

/// A phone's host has no server, so it answers on no port.
#[cfg(target_os = "ios")]
fn port_of(_folder: &Path, _pid: u32) -> u16 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lock, once it is free: within two seconds of being let go. It
    /// is not always free at once here: a program being started anywhere in
    /// this test process (other tests start shells) holds, for a moment, a
    /// copy of every file open in it, and the lock belongs to the open file.
    fn taken_once_free(folder: &Path) -> File {
        let mut last = None;
        for _ in 0..400 {
            match take(folder) {
                Ok(file) => return file,
                Err(held) => last = Some(held),
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the lock of {} never came free: {last:?}", folder.display());
    }

    #[test]
    fn a_second_taker_of_the_same_state_is_told_who_holds_it_and_it_is_free_once_let_go() {
        let folder = std::env::temp_dir().join(format!("dry-lock-{}", std::process::id()));
        let first = take(&folder).unwrap();
        // A second handle is refused as another process would be: the
        // lock belongs to the open file, not to the process.
        assert_eq!(take(&folder).unwrap_err(), NotStarted::Held(Held { pid: std::process::id(), port: 0 }));
        drop(first);
        // Free again once the first host lets go.
        drop(taken_once_free(&folder));
        // A place no folder can be made in is a sentence, not a holder.
        let file = folder.join(LOCK);
        assert!(matches!(take(&file), Err(NotStarted::Failed(why)) if why.contains("running.lock")));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn whoever_came_second_is_told_who_holds_the_folder_in_a_sentence() {
        let folder = Path::new("state");
        assert_eq!(Held { pid: 4242, port: 50123 }.sentence(folder), "A host already runs the state in state: process 4242, on port 50123.");
        assert_eq!(Held { pid: 4242, port: 0 }.sentence(folder), "A host already runs the state in state: process 4242.");
        assert_eq!(Held { pid: 0, port: 0 }.sentence(folder), "A host already runs the state in state: a process that has not said which it is.");
    }
}
