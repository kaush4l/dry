//! Machine: what a session in the embedded mode keeps of its own Linux
//! machine, beside what every session keeps. One key more in its document,
//! `machine`, as a session on another dry has `far` (`far.rs`):
//!
//! ```text
//!   sessions/shell-4/session.json   { "number": 4, "kind": "shell", "mode": "embedded", …,
//!                                     "machine": { "network": true, "disk": "dry-shell-4-18b2c0f3a1" } }
//! ```
//!
//! | key | means | who writes it |
//! |---|---|---|
//! | `network` | whether the machine may fetch from the hosts on the person's list. Left out: no. | the tool `allow_machine_network`, which is the person's yes |
//! | `disk` | the name of the disk the machine keeps its changes on, so what is installed is there at its next start. Left out: none yet. | the app, the first time the machine starts |
//! | `left` | the agent it was made for was deleted, so no other agent works in it. Left out: no. | the app, when the person deletes the agent |
//!
//! `Session` does not hold the key, so `documents::write` carries it over
//! from the document already kept, and every other writer of a session
//! leaves it as it is.
//!
//! The network is off until the person says yes, for each machine. A model
//! cannot say it: this file is reached only through the app's own tools
//! (`tools.rs`), which a model is never given (its tools are the engine's
//! table, `dry_core::engine::declaration`), and a program inside the
//! machine reaches nothing of the app's at all. The switch is read when
//! the machine starts; switching it off also drops what a running machine
//! has open, at the host's next look (`kernel_host/sessions.rs`).

use dry_core::machine::Mode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::documents;
use crate::store::Store;

/// The key in a session's document that says what is kept of its machine.
pub const KEY: &str = "machine";

/// What a browser page says when asked to switch a machine's network on:
/// it has no way to carry one.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub const NOT_FROM_A_PAGE: &str = "A browser page cannot reach package hosts itself: it opens no connection of its own, and the hosts do not answer a page from another site. So a Linux machine in a page has no network but the package indexes, which the page asks for it; in the Mac app the app carries it.";

/// What is kept of a session's machine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    /// Whether it may fetch from the hosts on the person's list.
    #[serde(default)]
    pub network: bool,
    /// The name of the disk it keeps its changes on. Empty: none yet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub disk: String,
    /// The person asked for it here while another tab of the browser ran
    /// it: its next start takes it from there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub take: bool,
    /// It was made for one agent alone, and that agent was deleted: no
    /// other is put in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
}

/// The `machine` key of the document kept for `id`, as it is: for
/// `documents::write` to carry over.
pub fn kept(store: &dyn Store, id: &str) -> Option<Value> {
    let bytes = store.read_bytes(&documents::document(id)).ok().flatten()?;
    let tree: Value = serde_json::from_slice(&bytes).ok()?;
    tree.get(KEY).filter(|kept| kept.is_object()).cloned()
}

/// What is kept of the machine of the session `id`. Nothing kept, or
/// something that cannot be read: a machine with no network and no disk.
pub fn read(store: &dyn Store, id: &str) -> Machine {
    kept(store, id).and_then(|kept| serde_json::from_value(kept).ok()).unwrap_or_default()
}

/// Keep `machine` for the session `id`, whose document is there: only this
/// key of it changes.
pub fn write(store: &dyn Store, id: &str, machine: &Machine) -> Result<(), String> {
    let file = documents::document(id);
    let bytes = store.read_bytes(&file)?.ok_or_else(|| format!("{id}: no session by that id"))?;
    let mut tree: Value = serde_json::from_slice(&bytes).map_err(|problem| format!("{file}: {problem}"))?;
    tree[KEY] = serde_json::to_value(machine).map_err(|problem| problem.to_string())?;
    store.write_bytes(&file, &serde_json::to_vec_pretty(&tree).map_err(|problem| problem.to_string())?)
}

/// The name of the disk of the session `id`, made and kept now when it has
/// none: the session's id, then the moment it was made, so no two disks
/// ever share a name, whichever state folder their sessions are kept in.
// (Called where a machine is started: a computer's hidden page, a browser's page.)
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn disk(store: &dyn Store, id: &str, now_nanos: u128) -> Result<String, String> {
    let mut machine = read(store, id);
    if machine.disk.is_empty() {
        machine.disk = format!("dry-{id}-{now_nanos:x}");
        write(store, id, &machine)?;
    }
    Ok(machine.disk)
}

/// The tool `allow_machine_network`: the person says whether the Linux
/// machine of the session `id` may fetch from the hosts on their list.
pub fn allow_network(store: &dyn Store, id: &str, yes: bool) -> Result<String, String> {
    let session = documents::read(store, id)?;
    if session.mode != Mode::Embedded {
        return Err(format!("{id}: it has no Linux machine of its own: it runs {}", if session.mode == Mode::Connect { "on another dry" } else { "on this computer, as you" }));
    }
    #[cfg(target_family = "wasm")]
    if yes {
        return Err(format!("{id}: {NOT_FROM_A_PAGE}"));
    }
    let mut machine = read(store, id);
    machine.network = yes;
    write(store, id, &machine)?;
    Ok(match (yes, session.state.alive()) {
        (true, true) => format!("{id}: its Linux machine may fetch from the hosts on your list from its next start: stop it and open it again. It reaches nothing else, not this Mac and not your home network"),
        (true, false) => format!("{id}: its Linux machine may fetch from the hosts on your list when it is next opened. It reaches nothing else, not this Mac and not your home network"),
        (false, _) => format!("{id}: its Linux machine reaches no network"),
    })
}

/// The tool `delete_machine_disk`: delete the disk the Linux machine of
/// the session `id` keeps its changes on, and what was installed with it.
/// Refused while its program runs: a machine's disk is not taken from
/// under it. Its next start begins on a fresh one.
pub fn delete_disk(store: &dyn Store, id: &str) -> Result<String, String> {
    let session = documents::read(store, id)?;
    if session.mode != Mode::Embedded {
        return Err(format!("{id}: it has no Linux machine of its own, so no disk of one"));
    }
    if session.state.alive() {
        return Err(format!("{id}: its program runs on that disk: stop it first, then delete its disk"));
    }
    let mut machine = read(store, id);
    if machine.disk.is_empty() {
        return Ok(format!("{id}: its Linux machine has no disk yet, so there is nothing to delete"));
    }
    delete_where_kept(id, &machine.disk).map_err(|why| format!("{id}: its disk was not deleted: {why}"))?;
    machine.disk.clear();
    write(store, id, &machine)?;
    Ok(format!("{id}: the disk of its Linux machine is deleted, and what was installed on it. It starts on a fresh one when next opened"))
}

/// Delete a disk where this app keeps its machines' disks: a Mac's hidden
/// page, a browser's page. Asked, and not waited for.
#[cfg(target_os = "macos")]
fn delete_where_kept(id: &str, disk: &str) -> Result<(), String> {
    crate::kernel_host::delete_disk(id, disk)
}

#[cfg(target_family = "wasm")]
fn delete_where_kept(id: &str, disk: &str) -> Result<(), String> {
    crate::web::kernels::forget_disk(id, disk)
}

#[cfg(not(any(target_os = "macos", target_family = "wasm")))]
fn delete_where_kept(_id: &str, _disk: &str) -> Result<(), String> {
    Err("no Linux machine runs here, so none keeps a disk here".to_string())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::sessions::{Session, State};
    use crate::store::Database;
    use dry_core::machine::Ended;

    fn session(id: &str, mode: Mode, state: State) -> Session {
        Session { id: id.into(), number: 1, kind: "shell".into(), mode, folder: "/home/user".into(), ran: false, run: None, state }
    }

    #[test]
    fn a_machines_network_is_off_until_the_person_says_yes_and_off_again_when_they_say_no() {
        let store = Database::in_memory();
        documents::write(&store, &session("shell-1", Mode::Embedded, State::Ended(Ended::Stopped))).unwrap();
        // Nothing kept: off, and no disk.
        assert_eq!(read(&store, "shell-1"), Machine::default());
        assert!(!read(&store, "shell-1").network);
        let said = allow_network(&store, "shell-1", true).unwrap();
        assert_eq!(said, "shell-1: its Linux machine may fetch from the hosts on your list when it is next opened. It reaches nothing else, not this Mac and not your home network");
        assert!(read(&store, "shell-1").network);
        assert_eq!(allow_network(&store, "shell-1", false), Ok("shell-1: its Linux machine reaches no network".to_string()));
        assert!(!read(&store, "shell-1").network);
        // One that runs is told when the yes takes effect.
        documents::write(&store, &session("shell-1", Mode::Embedded, State::Running)).unwrap();
        assert!(allow_network(&store, "shell-1", true).unwrap().contains("from its next start: stop it and open it again"));
    }

    #[test]
    fn only_a_session_with_a_machine_of_its_own_has_a_network_to_switch() {
        let store = Database::in_memory();
        documents::write(&store, &session("shell-2", Mode::Native, State::Running)).unwrap();
        assert_eq!(allow_network(&store, "shell-2", true), Err("shell-2: it has no Linux machine of its own: it runs on this computer, as you".to_string()));
        assert_eq!(allow_network(&store, "shell-9", true), Err("shell-9: no session by that id".to_string()));
        assert!(allow_network(&store, "../x", true).is_err());
        assert_eq!(kept(&store, "shell-2"), None);
    }

    #[test]
    fn what_is_kept_of_a_machine_stays_when_its_session_is_written_again() {
        let store = Database::in_memory();
        let mut kept_session = session("shell-3", Mode::Embedded, State::Asked);
        documents::write(&store, &kept_session).unwrap();
        allow_network(&store, "shell-3", true).unwrap();
        assert_eq!(disk(&store, "shell-3", 0x18b2).as_deref(), Ok("dry-shell-3-18b2"));
        // The host writes the session as it starts, runs and ends: the key stays.
        for state in [State::Running, State::Ended(Ended::Code(0)), State::Asked] {
            kept_session.state = state;
            kept_session.ran = true;
            documents::write(&store, &kept_session).unwrap();
            assert_eq!(read(&store, "shell-3"), Machine { network: true, disk: "dry-shell-3-18b2".into(), ..Machine::default() });
        }
        // Its disk keeps its name: asked again, later, it is the same one.
        assert_eq!(disk(&store, "shell-3", 0xffff).as_deref(), Ok("dry-shell-3-18b2"));
        // And the session reads back as it was written.
        assert_eq!(documents::read(&store, "shell-3").unwrap(), kept_session);
    }

    #[test]
    fn a_disk_is_deleted_only_for_a_stopped_session_that_has_one() {
        let store = Database::in_memory();
        documents::write(&store, &session("shell-5", Mode::Embedded, State::Running)).unwrap();
        // None yet: nothing to delete, and nothing is asked of any page.
        assert_eq!(delete_disk(&store, "shell-5"), Err("shell-5: its program runs on that disk: stop it first, then delete its disk".to_string()));
        documents::write(&store, &session("shell-5", Mode::Embedded, State::Ended(Ended::Stopped))).unwrap();
        assert_eq!(delete_disk(&store, "shell-5"), Ok("shell-5: its Linux machine has no disk yet, so there is nothing to delete".to_string()));
        documents::write(&store, &session("shell-6", Mode::Native, State::Closed)).unwrap();
        assert_eq!(delete_disk(&store, "shell-6"), Err("shell-6: it has no Linux machine of its own, so no disk of one".to_string()));
        // With a disk, and no window to ask in a test: refused, and the name is kept.
        disk(&store, "shell-5", 7).unwrap();
        if let Err(refused) = delete_disk(&store, "shell-5") {
            assert!(refused.starts_with("shell-5: its disk was not deleted: "), "{refused}");
            assert_eq!(read(&store, "shell-5").disk, "dry-shell-5-7");
        }
    }

    #[test]
    fn a_models_tool_call_cannot_switch_a_machines_network_on() {
        use dry_core::engine::declaration::{TOOLS, toolbox};
        use dry_core::engine::{Call, Heard};
        use dry_core::machine::MemoryMachine;
        let store = Database::in_memory();
        documents::write(&store, &session("shell-7", Mode::Embedded, State::Running)).unwrap();
        // The tools a model is given are the engine's table: none of them is the switch, by any name.
        for declared in TOOLS {
            assert!(!declared.name.contains("network") && !declared.name.contains("allow") && !declared.name.contains("disk"), "{}", declared.name);
        }
        // A model that calls the app's tool by its name is told there is none, in every mode, and nothing changes.
        for mode in [Mode::Native, Mode::Embedded, Mode::Connect] {
            for name in ["allow_machine_network", "allow-machine-network", "delete_machine_disk"] {
                let call = Call { id: "1".into(), name: name.into(), with: serde_json::json!({ "id": "shell-7", "answer": "yes" }) };
                match toolbox(mode).run_on(&call, &mut MemoryMachine::default()) {
                    Heard::CameBack { failed, .. } => assert!(failed, "{name} came back as done"),
                    other => panic!("{name}: {other:?}"),
                }
                assert_eq!(read(&store, "shell-7"), Machine::default());
            }
        }
        // The app's own tool, which only the person's window and command line call, is the one way.
        assert!(crate::tools::call(&store, "allow_machine_network", serde_json::json!({ "id": "shell-7", "answer": "maybe" })).is_err());
        assert!(!read(&store, "shell-7").network);
        crate::tools::call(&store, "allow_machine_network", serde_json::json!({ "id": "shell-7", "answer": "yes" })).unwrap();
        assert!(read(&store, "shell-7").network);
    }

    #[test]
    fn a_key_that_cannot_be_read_is_a_machine_with_no_network() {
        let store = Database::in_memory();
        documents::write(&store, &session("shell-4", Mode::Embedded, State::Asked)).unwrap();
        for odd in [r#""yes""#, r#"{"network":"yes"}"#, "true", "[true]"] {
            let text = format!(r#"{{"number":4,"kind":"shell","mode":"embedded","folder":"/home/user","state":"asked","machine":{odd}}}"#);
            store.write_bytes(&documents::document("shell-4"), text.as_bytes()).unwrap();
            assert_eq!(read(&store, "shell-4"), Machine::default(), "{odd}");
        }
    }
}
