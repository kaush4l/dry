//! Steered: the instances the pages show and the person steers. They are
//! the ones kept here, or, while this app is connected to a server, that
//! server's. Which one is chosen once, when the app connects or
//! disconnects (`connect::Showing`); the tools and the pages
//! only ever talk to a `Steered`, and never ask which it is.
//!
//! | this app is      | the instances shown are     | `Steered` is      | its steps run      |
//! |------------------|-----------------------------|-------------------|--------------------|
//! | on its own       | those in its own store      | `Kept`            | here, in the background |
//! | connected        | the server's, mirrored      | `dry_client::Remote` | on the server; none here |
//! | a browser page (later) | the server it was opened from | its own client, in `web/` | on the server |
//!
//! `Steered` is the core's `Instances` (list, open, act, version, status)
//! and the few things only the app asks of a set: may a new one be started
//! here, start one with a model and a folder named, change the model one
//! asks, who answered its questions, and what only this machine knows of it
//! (`KnownHere`). Which instances this app runs itself is not asked of it: the
//! window always runs those kept in its own store (`main::reload`),
//! whichever set it shows.
//!
//! (Java: an interface that extends another. `Kept` is the class in this
//! folder; `Remote` is a class of the client crate, and the app adds this
//! interface to it in `connect/`.)

use std::collections::BTreeMap;

use dry_core::instances::{Begin, Instances, Who};

use super::before::Changed;

/// What only the machine that runs an instance knows of it, for its own
/// window: none of it is sent to another device.
#[derive(Clone, Debug, PartialEq)]
pub struct KnownHere {
    /// The person's folder it works in, whole; `None`: one of its own.
    pub works_in: Option<String>,
    /// The endpoint file it asks, by name.
    pub model: String,
    /// Where its tools take effect: on this machine, or in a Linux
    /// machine of its own inside a page. The panel's words follow it.
    pub mode: dry_core::machine::Mode,
    /// Whether its program's own session can go on in a terminal.
    pub has_a_terminal: bool,
    /// The files it changed, or why they cannot be shown.
    pub changed: Result<Vec<Changed>, String>,
}

/// The instances the pages show and the person steers: kept here, or a
/// far server's. Every method answers at once, as `Instances`' do.
pub trait Steered: Instances {
    /// Whether a new instance may be started: always here; on a far
    /// server, only while it allows its clients to.
    fn may_start(&self) -> bool;

    /// Start a new instance of the engine named, asking the model named
    /// when one is (only here: a far server picks its own), begun with what
    /// the person chose, and told its first words when there are any: they
    /// go with the start, as a far server's new run is known here only
    /// later. Says what was done, or why it cannot be.
    fn start(&self, engine: &str, model: Option<&str>, words: Option<&str>, begin: &Begin) -> Result<String, String>;

    /// Where the pictures of this one, which runs on a far server, are asked for.
    fn pictures_of(&self, id: &str) -> Option<super::pictures::Place> {
        let _ = id;
        None
    }

    /// Whether the instances are kept in this app's own store, so the
    /// endpoint files there are the ones a new one asks. Not so for a far
    /// server's, which is the default: that server has models of its own.
    fn kept_here(&self) -> bool {
        false
    }

    /// Ask the model of this endpoint file from now on. Only for those kept
    /// here: a far server's endpoint files are its own, so by default it is
    /// refused.
    fn change_model(&self, id: &str, model: &str) -> Result<String, String> {
        let _ = model;
        Err(format!("{id}: runs on a server, which picks the model it asks: change it there."))
    }

    /// What only this machine knows of the instance `id`; `None` for one
    /// that runs on a far server.
    fn known_here(&self, id: &str) -> Option<KnownHere> {
        let _ = id;
        None
    }

    /// Who answered each question of the instance `id`, by the id of the
    /// call asked about. None are known of a far server's instances (its
    /// mirror does not carry them), so by default none are said.
    fn answered_by(&self, id: &str) -> BTreeMap<String, Who> {
        let _ = id;
        BTreeMap::new()
    }
}
