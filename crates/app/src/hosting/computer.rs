//! What only a computer runs for a host: the sessions' terminals and the
//! network server. Each time the host looks, both are made as their
//! documents say; when it stops, both are stopped. A phone runs neither
//! (`phone.rs` has the same functions, doing nothing).
//!
//! ```text
//!   new            ──► a token for this run of the host; a file left by a host that is gone is removed
//!   keep_up(store) ──► Serving::keep_up   the server, as server/wish.json says
//!                  ├─► the host's file    written when the server listens, again when its port changed (`local.rs`)
//!                  ├─► Embedded::keep_up  on a Mac: a Linux machine for each session in the embedded mode (`kernel_host/`)
//!                  ├─► Connected::keep_up a remote control for each session that runs on another dry (`sessions/connected.rs`)
//!                  ├─► Pumps::keep_up     a terminal and a pump for each other session asked for
//!                  └─► Serving::looked    the server's open streams look again: a session started, a switch moved
//!   a pump's thread ends, or the server's thread took a client's action
//!                  └─► wake ──► the host's thread looks again, and tells its subscribers
//!   stop(store)    ──► every pump stopped and its terminal closed, the documents say closed
//!                      (a session on another dry is only left: it is asked for again at the next start),
//!                      the server stopped, the host's file removed
//! ```

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use dry_server::Local;

use super::Looks;
use super::local::{self, Reached};
use crate::serve::Serving;
use crate::sessions::connected::Connected;
use crate::sessions::running::Pumps;
use crate::sessions::{documents, left_behind};
use crate::store::Store;

/// What the server card shows of the server this host holds.
pub type Shown = crate::serve::Shown;

/// The terminals and the server of one host.
pub struct Computer {
    /// The state folder, where the host's file goes.
    folder: PathBuf,
    pumps: Pumps,
    // (milestone 3, a Mac's) The terminals of the sessions in the embedded
    // mode: shells in Linux machines of the app's own (`kernel_host/`).
    #[cfg(target_os = "macos")]
    embedded: crate::kernel_host::sessions::Embedded,
    /// The remote controls of the sessions that run on another dry.
    connected: Connected,
    serving: Serving,
    /// Told by a pump's thread when its program ended, and by the server's
    /// thread after a client acted: the host's thread then looks again.
    wake: Sender<()>,
    /// The token of this run of the host, for its file. `None` when it
    /// could not be made: then no program is local, and no file is written.
    token: Option<String>,
    /// The port the host's file says now; `None` while there is no file.
    written: Option<u16>,
    /// What went wrong while this was made, said at the first look.
    problems: Vec<String>,
}

impl Computer {
    /// Nothing runs yet. `lan`: the server, while it is switched on, is
    /// reached from the home network; else from this machine only. `quit`:
    /// told when a program on this machine asks the host to stop. `looks`:
    /// how the server's thread has this host look, after a tool was called
    /// through it.
    ///
    /// A host's file found in the folder is removed: this host holds the
    /// folder's lock, so the one that wrote it is gone and stopped nothing.
    pub fn new(folder: &Path, lan: bool, wake: Sender<()>, quit: Sender<()>, looks: Looks) -> Computer {
        let listen = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        let mut problems: Vec<String> = local::remove(folder).err().into_iter().map(|problem| format!("the file of a host that is gone was not removed: {problem}")).collect();
        let (token, kept) = match Local::make() {
            Ok((token, kept)) => (Some(token), Some(kept)),
            Err(problem) => {
                problems.push(format!("no program on this machine can reach the host: {problem}"));
                (None, None)
            }
        };
        let serving = Serving::new(folder.to_path_buf(), IpAddr::V4(listen), kept, quit, looks);
        Computer {
            folder: folder.to_path_buf(),
            pumps: Pumps::default(),
            #[cfg(target_os = "macos")]
            embedded: Default::default(),
            connected: Connected::default(),
            serving,
            wake,
            token,
            written: None,
            problems,
        }
    }

    /// At the start, before anything is opened: a session whose document
    /// still says it runs was left by a host that is gone (a crash), and
    /// its terminal with it, so its document says closed.
    pub fn begin(&mut self, store: &dyn Store) -> Result<(), String> {
        left_behind(store).map(|_| ()).map_err(|problem| format!("the sessions left running were not written as closed: {problem}"))
    }

    /// Make the server and the sessions' terminals as the documents in
    /// `store` say: the server first, as the window's page lists them.
    /// What could not be done is given back, a sentence each.
    pub fn keep_up(&mut self, store: &dyn Store) -> Vec<String> {
        // (`take`: said once, and then forgotten.)
        let mut problems = std::mem::take(&mut self.problems);
        problems.extend(self.serving.keep_up(store, &self.wake).err());
        problems.extend(self.keep_file().err().map(|problem| format!("the host's file: {problem}")));
        let kept = documents::all(store, &mut Vec::new());
        // (milestone 3, a Mac's) The sessions in the embedded mode are the
        // kernel host's to keep up; the others are given back for the pumps.
        #[cfg(target_os = "macos")]
        let kept = self.embedded.keep_up(store, kept, &self.wake, &mut problems);
        // The sessions that run on another dry are the remote controls';
        // what is left is this computer's own.
        let kept = self.connected.keep_up(store, kept, &self.wake, &mut problems);
        problems.extend(self.pumps.keep_up(store, &kept, Some(&self.wake)).into_iter().map(|problem| format!("a session: {problem}")));
        // Last: what the streams then read is as this look left it.
        self.serving.looked(store);
        problems
    }

    /// Make the host's file say where the server listens now: written when
    /// it starts to, again when its port changed, removed when it stopped.
    fn keep_file(&mut self) -> Result<(), String> {
        let Some(token) = &self.token else { return Ok(()) };
        let reached = self.serving.reached();
        let port = reached.map(|(port, _)| port);
        if port == self.written {
            return Ok(());
        }
        match reached {
            Some((port, pin)) => local::write(&self.folder, &Reached { pid: std::process::id(), port, pin: pin.to_link(), token: token.clone() })?,
            None => local::remove(&self.folder)?,
        }
        self.written = port;
        Ok(())
    }

    /// How many programs run in terminals here.
    pub fn running(&self) -> usize {
        // (milestone 3, a Mac's) And those in Linux machines of the app's own.
        #[cfg(target_os = "macos")]
        return self.pumps.running() + self.embedded.running();
        #[cfg(not(target_os = "macos"))]
        self.pumps.running()
    }

    /// What the server card shows of the server.
    pub fn shown(&self) -> Shown {
        self.serving.shown()
    }

    /// The host stops: no program is left running with no host to move its
    /// bytes, each running session's document says closed, the server
    /// listens no more, and the host's file is gone. `store` is the
    /// state's, or why it could not be opened.
    pub fn stop(&mut self, store: Result<&dyn Store, String>) -> Result<(), String> {
        self.pumps.stop_all();
        // (milestone 3, a Mac's) And every Linux machine of the app's own.
        #[cfg(target_os = "macos")]
        self.embedded.stop_all();
        // The remote controls only leave: their programs run on, elsewhere.
        self.connected.stop_all();
        self.serving.stop();
        // Not being able to remove it stops nothing: the next host does.
        if self.written.take().is_some() {
            let _ = local::remove(&self.folder);
        }
        store.and_then(left_behind).map(|_| ()).map_err(|problem| format!("the sessions were not written as closed: {problem}"))
    }
}
