//! `dry stop` and `dry rm`: stop what runs, and take a session off the list.
//!
//! ```text
//!   dry stop shell-1   ──► POST /v1/sessions/shell-1/stop   ──► "shell-1: stopped"   (it stays listed, as ended)
//!   dry stop helper-1  ──► tool stop_instance               ──► its run is stopped; it waits for words
//!   dry rm shell-1     ──► POST /v1/sessions/shell-1/remove ──► "shell-1: removed"   (its program ended, if it ran)
//!   dry rm helper-1    ──► refused: the app has no tool that removes an instance yet
//! ```
//!
//! The host looks before it answers either: by then the program is ended.
//! With `--json` the result is the host's own `{"done":"…"}`.

use std::path::Path;

use dry_client::LocalHost;
use dry_core::remote::Done;
use serde_json::json;

use super::reach::{self, Kind};
use super::{Failed, Says};

/// Stop the session's program, or the instance's run.
pub fn stop(host: &LocalHost, folder: &Path, id: &str, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let done = match reach::kind_of(host, id)? {
        Kind::Session => reach::post(host, &format!("/v1/sessions/{id}/stop"), &json!({}))?,
        Kind::Instance => Done { done: reach::said(host, folder, "stop_instance", json!({ "id": id }))? },
    };
    say(&done, as_json, says)
}

/// Remove the session: it leaves the list.
pub fn remove(host: &LocalHost, id: &str, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    match reach::kind_of(host, id)? {
        Kind::Session => say(&reach::post(host, &format!("/v1/sessions/{id}/remove"), &json!({}))?, as_json, says),
        Kind::Instance => Err(Failed::refused(format!("{id} is an instance: the app has no tool that removes one yet. `dry stop {id}` stops its run."))),
    }
}

fn say(done: &Done, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    match as_json {
        true => says.json(done),
        false => says.line(&done.done),
    }
}
