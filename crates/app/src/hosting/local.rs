//! The host's own file: how a program on this machine, run by the same
//! user, finds the host of a state folder and is let in without pairing.
//!
//! ```text
//!   state/host.json   {"pid": 4242, "port": 50123, "pin": "…43 letters…", "token": "…64 letters…"}
//!
//!   the host's server listens ──► written, readable by its user only (mode 600)
//!   the server's port changed ──► written again
//!   the host stops            ──► removed
//!   a host starts and finds one ─► removed: it holds the folder's lock, so whoever wrote it is gone
//!
//!   dry quit, dry serve --detached ──► read ──► 127.0.0.1:<port>, the key pinned, the token in a header
//! ```
//!
//! | field   | what it is |
//! |---------|------------|
//! | `pid`   | the host's process, to say who it is |
//! | `port`  | where its server listens, on `127.0.0.1` |
//! | `pin`   | the pin of the server's key, as an invite link writes it: whoever reads the file talks only to that key |
//! | `token` | made new each time a host starts; the server keeps only its hash |
//!
//! The token is why the file is private: whoever can read it is let in as
//! the person at this machine. It is never printed, never put in an
//! address, and never written anywhere else.
//!
//! It is a file in the state folder whatever keeps the documents (files or
//! the database): a second program must read it without opening the store,
//! which a database refuses to a second program.

use std::fmt;
use std::path::Path;
use std::process::{Command, Stdio};

use dry_client::LocalHost;
use dry_core::remote::Pin;
use serde::{Deserialize, Serialize};

use crate::store::{Files, Store};

/// The file a host writes while its server listens.
pub const FILE: &str = "host.json";

/// What the host's file says: who the host is and how it is reached.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Reached {
    pub pid: u32,
    pub port: u16,
    pub pin: String,
    pub token: String,
}

/// Printed without the token: a printed state must never hand it out.
impl fmt::Debug for Reached {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Reached {{ pid: {}, port: {}, pin: {}, token: (not shown) }}", self.pid, self.port, self.pin)
    }
}

impl Reached {
    /// The host as a program on this machine calls it.
    pub fn host(&self) -> Result<LocalHost, String> {
        let pin = Pin::from_link(&self.pin).map_err(|problem| format!("{FILE}: {problem}"))?;
        Ok(LocalHost { port: self.port, pin, token: self.token.clone() })
    }

    /// Whether the process that wrote the file is still there.
    pub fn still_there(&self) -> bool {
        is_there(self.pid)
    }
}

/// Whether a process with this id runs. (`kill -0` only asks; it is the
/// system's own command, as the terminals use.)
#[cfg(not(windows))]
pub fn is_there(pid: u32) -> bool {
    let asked = Command::new("kill").args(["-0", &pid.to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    asked.is_ok_and(|status| status.success())
}

/// Windows has no `kill`: its own command lists the processes, here the one
/// with this id. It ends well either way, so what it wrote is read.
#[cfg(windows)]
pub fn is_there(pid: u32) -> bool {
    let only_it = format!("PID eq {pid}");
    let asked = Command::new("tasklist").args(["/FI", &only_it, "/FO", "CSV", "/NH"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    asked.is_ok_and(|asked| lists(&String::from_utf8_lossy(&asked.stdout), pid))
}

/// Whether a list of Windows processes has this one: a line for each,
/// `"dry.exe","4242","Console","1","12,345 K"`. With none it is a sentence
/// in the person's language, so the id is looked for only in its place.
#[cfg(any(windows, test))]
fn lists(said: &str, pid: u32) -> bool {
    said.lines().any(|line| line.split("\",\"").nth(1) == Some(pid.to_string().as_str()))
}

/// The id of a process that has ended: no longer anybody's. (This test's
/// own program, asked what it takes: it is on every system.)
#[cfg(test)]
pub fn one_that_ended() -> u32 {
    let mut ended = Command::new(std::env::current_exe().unwrap()).arg("--help").stdout(Stdio::null()).spawn().unwrap();
    let pid = ended.id();
    ended.wait().unwrap();
    pid
}

/// Write the host's file in the state folder, for its user alone to read.
pub fn write(folder: &Path, reached: &Reached) -> Result<(), String> {
    let bytes = serde_json::to_vec(reached).map_err(|problem| format!("{FILE}: {problem}"))?;
    Files::new(folder).write_private(FILE, &bytes)
}

/// The host's file in the state folder; `None` when there is none.
pub fn read(folder: &Path) -> Result<Option<Reached>, String> {
    let Some(bytes) = Files::new(folder).read_bytes(FILE)? else { return Ok(None) };
    serde_json::from_slice(&bytes).map(Some).map_err(|problem| format!("{}: {problem}", folder.join(FILE).display()))
}

/// Take the host's file away. Fine when there is none.
pub fn remove(folder: &Path) -> Result<(), String> {
    Files::new(folder).remove_bytes(FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reached() -> Reached {
        Reached { pid: std::process::id(), port: 50123, pin: Pin([7; 32]).to_link(), token: "a".repeat(64) }
    }

    // (Permissions as a Mac and Linux have them.)
    #[cfg(unix)]
    #[test]
    fn the_hosts_file_is_read_back_as_written_and_only_its_user_may_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("dry-hosts-own-file-{}", std::process::id()));
        assert_eq!(read(&folder), Ok(None));
        write(&folder, &reached()).unwrap();
        assert_eq!(read(&folder), Ok(Some(reached())));
        // (`& 0o777`: the permission bits alone; 600 is read and write for its user, nothing for anyone else.)
        let mode = std::fs::metadata(folder.join(FILE)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        // Exactly the four fields, in this order.
        let text = std::fs::read_to_string(folder.join(FILE)).unwrap();
        assert_eq!(text, format!(r#"{{"pid":{},"port":50123,"pin":"{}","token":"{}"}}"#, std::process::id(), Pin([7; 32]).to_link(), "a".repeat(64)));
        // Written again over one that is there, it is still private.
        write(&folder, &Reached { port: 50124, ..reached() }).unwrap();
        assert_eq!(std::fs::metadata(folder.join(FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(read(&folder).unwrap().map(|reached| reached.port), Some(50124));
        remove(&folder).unwrap();
        assert_eq!(read(&folder), Ok(None));
        assert_eq!(remove(&folder), Ok(()), "none to remove is as asked");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_file_that_does_not_read_is_a_sentence_and_the_token_is_never_printed() {
        let folder = std::env::temp_dir().join(format!("dry-host-file-bad-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(FILE), "not json").unwrap();
        assert!(read(&folder).unwrap_err().contains("host.json"));
        let _ = std::fs::remove_dir_all(&folder);

        assert!(!format!("{:?}", reached()).contains(&"a".repeat(64)));
        assert_eq!(reached().host().map(|host| (host.port, host.pin)), Ok((50123, Pin([7; 32]))));
        assert!(Reached { pin: "short".into(), ..reached() }.host().unwrap_err().starts_with("host.json: short: not a pin"));
    }

    #[test]
    fn this_process_is_there_and_one_that_ended_is_not() {
        assert!(reached().still_there());
        assert!(!Reached { pid: one_that_ended(), ..reached() }.still_there());
    }

    #[test]
    fn a_list_of_windows_processes_has_only_the_one_whose_id_it_names() {
        let one = "\"dry.exe\",\"4242\",\"Console\",\"1\",\"12,345 K\"\r\n";
        assert!(lists(one, 4242));
        // Neither a part of the id, nor a number in another place.
        assert!(!lists(one, 42) && !lists(one, 1) && !lists(one, 345));
        assert!(!lists("INFO: No tasks are running which match the specified criteria.\r\n", 4242));
        assert!(!lists("", 4242));
    }
}
