//! For the tests of the commands that move the host's server (`pair`, a
//! `call` of `serve`): a real host in this test process, on a state folder
//! of its own, whose server listens on this machine alone.
//!
//! ```text
//!   Hosted::new("pair") ──► Host::start(state, lan: false) ──► look ──► state/host.json
//!   hosted.found()      ──► the host as a command finds it now (its port moves when its server is switched)
//!   dropped             ──► the host stopped, the folder removed
//! ```
//!
//! `dry serve` listens for the whole network once its server is switched
//! on; a test that did so would ask the machine's firewall about the test
//! program. The requests here are as real: TLS on 127.0.0.1, the token
//! from the host's own file. Every other command is tested with the
//! program itself (`tests/cli.rs`).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use dry_client::LocalHost;

use super::{Failed, Says, serve};
use crate::hosting::{Host, Setup, local};
use crate::instances::worker::Scripted;
use crate::network;
use crate::store::Files;

/// A host on a folder of its own, stopped and removed when dropped.
pub struct Hosted {
    root: PathBuf,
    pub state: PathBuf,
    // (`Option`: taken out to be stopped before the folder is removed.)
    host: Option<Host>,
    // Kept so the host's word that it was asked to quit has somewhere to go.
    _asked: Receiver<()>,
}

impl Hosted {
    /// A host for a new folder named after `test`: its server off, and
    /// when switched on at a port the system picks.
    pub fn new(test: &str) -> Hosted {
        let root = std::env::temp_dir().join(format!("dry-cli-hosted-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        network::keep_wish(&Files::new(&state), &network::Wish { port: 0, ..network::Wish::default() }).unwrap();
        let (quit, asked) = channel();
        // No instance is asked anything here: a worker with no replies.
        let worker = Arc::new(Scripted::new(Vec::new(), PathBuf::new()));
        let host = Host::start(&state, Setup { lan: false, worker, quit }).unwrap_or_else(|why| panic!("the folder is new, so the host starts: {why:?}"));
        host.look();
        Hosted { root, state, host: Some(host), _asked: asked }
    }

    pub fn host(&self) -> &Host {
        self.host.as_ref().expect("the host runs until this is dropped")
    }

    /// The host as a command finds it now.
    pub fn found(&self) -> LocalHost {
        serve::answering(&self.state).expect("the host answers").host().unwrap()
    }

    /// The token in the host's own file: what nothing may print.
    pub fn token(&self) -> String {
        local::read(&self.state).unwrap().expect("the host wrote its file").token
    }
}

impl Drop for Hosted {
    fn drop(&mut self) {
        if let Some(host) = self.host.take() {
            host.stop();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Run a command's own function, and give how it went with what it
/// printed: its result, and its notes.
pub fn said(run: impl FnOnce(&mut Says) -> Result<(), Failed>) -> (Result<(), Failed>, String, String) {
    let (mut result, mut notes) = (Vec::new(), Vec::new());
    let ran = run(&mut Says { result: &mut result, notes: &mut notes });
    (ran, String::from_utf8(result).unwrap(), String::from_utf8(notes).unwrap())
}
