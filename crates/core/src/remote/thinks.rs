//! What thinks on a server's machine, for the devices paired with it: the
//! programs the app knows, and the models of servers beside it. A device
//! that has none of its own, a browser page, asks through the server:
//!
//! | route                            | sends          | gets back   |
//! |----------------------------------|----------------|-------------|
//! | `GET  /v1/thinks`                | nothing        | `Thinkers`: the programs, there or not |
//! | `GET  /v1/thinks/servers`        | nothing        | `Thinkers`: the models of servers beside it, looked for now |
//! | `POST /v1/thinks/allow`          | `AllowThinker` | `Done`      |
//! | `POST /v1/thinks/chat/completions` | a request as model servers take it (`api: chat`), its `model` a `Thinker`'s name | the answer in pieces, as they give it |
//!
//! Any paired device may see them. Only the remote control may allow one or
//! ask one: a program answers on the person's own account.

use serde::{Deserialize, Serialize};

/// Where a model file of a paired page points: this, at the server's own address.
pub const THINKS: &str = "/v1/thinks";

/// Everything that can think there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Thinkers {
    /// The machine's name.
    pub computer: String,
    /// Whether this device may allow and ask them.
    pub may_use: bool,
    pub thinkers: Vec<Thinker>,
}

/// One of them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Thinker {
    /// What a request names it by: `claude`, or `1234/small` for the model
    /// `small` of the server at port 1234.
    pub name: String,
    /// The command that is run, for a program; nothing for a server's model.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line: String,
    /// Whether it is on that machine.
    pub there: bool,
    /// What it says its version is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// Whether it says somebody is signed in; none where it has no command that says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_in: Option<bool>,
    /// Whether the person said yes to that very line there.
    #[serde(default)]
    pub agreed: bool,
    /// How many tokens it holds, where that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<u32>,
    #[serde(default)]
    pub sees_pictures: bool,
    /// Whether it is the one the person picked to think there: a page that has none yet takes it.
    #[serde(default)]
    pub picked: bool,
}

/// The person's yes to one, given from a device: to the very line they were shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AllowThinker {
    pub name: String,
    pub line: String,
}
