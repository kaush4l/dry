//! Targets: what each system this app is built for is expected to do, in
//! one table. `host.rs` says what the app really does where it was built
//! (`host::found`), and the tests here hold the two together: a system that
//! gains or loses an ability without its cell being changed fails, and so
//! does a system that has no column.
//!
//! ```text
//!   EXPECTED (this file) ──┐
//!                          ├─► the same, on every system the tests run on
//!   host::found(ability) ──┘   a Mac · a browser · the iPhone simulator · Linux, Windows (check.yml)
//! ```
//!
//! To add an ability: a name in `Ability`, a row in `EXPECTED`, and an arm
//! in `host::found`, which the compiler asks for. The arm asks what the app
//! itself asks (`CANNOT_SERVE`, the tools offered, the sessions offered, a
//! document kept and read back), never the table. "yes" means it is
//! compiled in and offered: one that also needs a permission, a device or
//! a window is asked again while the app runs. So "yes" for a sandbox does
//! not say that a Linux machine starts: `dry --check-kernel` tries that.
//!
//! "yes" for listening or speaking says that a listener or a speaker is
//! built for that system. Whether it may be used is the person's to say
//! (`dry --check-senses`, and the app itself).
//!
//! Android has no column: GPUI has no part for it, so there is no app to
//! ask. `scripts/check-targets.sh` says which crates compile for it.
//!
//! The table is printed by `cargo test -p dry targets -- --nocapture`.

use crate::host;
use crate::store::Store;
use Ability::*;

/// A system the app is built for: the columns of the table, in its order.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(dead_code)] // each build is one of them
pub enum Target {
    Mac,
    Linux,
    Windows,
    Phone,
    Browser,
}

/// Something the app can do on some systems and not on others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ability {
    /// Keep a document, and read it back.
    KeepFiles,
    /// Be a server that other devices see and steer.
    Serve,
    /// Connect to a server on another machine.
    Connect,
    /// Run an agent here, wherever its tools then take effect.
    RunAgents,
    /// Give an agent a Linux machine of its own to work in.
    Sandbox,
    /// Give an agent this computer to work on: its programs and files.
    ThisComputer,
    /// Start a program that an engine's file names for its agent: an MCP server.
    StartPrograms,
    /// Work in a folder that the person chooses.
    ChooseFolder,
    /// Open a terminal and type in it.
    Terminal,
    /// Show the page a program serves inside the app.
    ShowServedPage,
    /// Turn speech into words.
    Listen,
    /// Say words aloud.
    Speak,
    /// Hear and speak by a model that runs in the app itself, or by a server.
    RunModels,
}

// Two short names, so the table's columns line up.
const YES: bool = true;
const NO: bool = false;

/// What is expected of each system, a row for each ability.
#[rustfmt::skip]
const EXPECTED: &[(Ability, [bool; 5])] = &[
    //                 Mac  Linux Windows Phone Browser
    (KeepFiles,      [YES, YES,  YES,    YES,  YES]),
    (Serve,          [YES, YES,  YES,    NO,   NO]),
    (Connect,        [YES, YES,  YES,    YES,  NO]),
    (RunAgents,      [YES, YES,  YES,    NO,   YES]),
    (Sandbox,        [YES, NO,   NO,     NO,   YES]),
    (ThisComputer,   [YES, YES,  NO,     NO,   NO]),
    (StartPrograms,  [YES, YES,  NO,     NO,   NO]),
    (ChooseFolder,   [YES, YES,  YES,    NO,   NO]),
    (Terminal,       [YES, YES,  NO,     NO,   YES]),
    (ShowServedPage, [NO,  NO,   NO,     NO,   YES]),
    (Listen,         [YES, NO,   NO,     NO,   YES]),
    (Speak,          [YES, NO,   NO,     NO,   YES]),
    // Elsewhere no microphone or loudspeaker is reached yet, and a page has one thread (docs/models.md).
    (RunModels,      [YES, NO,   NO,     NO,   NO]),
];

/// Every ability, for what must know each of them (`permissions.rs`).
pub fn abilities() -> impl Iterator<Item = Ability> {
    EXPECTED.iter().map(|(ability, _)| *ability)
}

/// The document `keep` keeps.
fn a_document() -> serde_json::Value {
    serde_json::json!({ "look": { "theme": "Abyss" } })
}

/// Keep a document in `store`, the kind this system has.
pub fn keep(store: &dyn Store) -> Result<(), String> {
    store.write("tried", None, &a_document(), &serde_json::Value::Null).map(|_| ())
}

/// Whether `store` reads that document back the same.
pub fn is_kept(store: &dyn Store) -> Result<(), String> {
    match store.read("tried") {
        Some(found) if found.tree == a_document() => Ok(()),
        _ => Err("What was kept did not read back the same.".to_string()),
    }
}

// The same checks on every system. In a browser some of what they ask is
// waited for, and each needs its own mark, the only one its runner looks for.
#[cfg(not(target_family = "wasm"))]
mod tests {
    #[test]
    fn this_system_can_do_what_the_table_says_and_nothing_else() {
        pollster::block_on(super::found_as_expected());
    }

    #[test]
    fn what_cannot_be_done_here_says_why_in_a_sentence() {
        pollster::block_on(super::each_no_is_a_sentence());
    }

    #[test]
    fn each_ability_has_one_row() {
        super::one_row_each();
    }
}
#[cfg(target_family = "wasm")]
mod tests {
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    async fn this_system_can_do_what_the_table_says_and_nothing_else() {
        super::found_as_expected().await;
    }

    #[wasm_bindgen_test]
    async fn what_cannot_be_done_here_says_why_in_a_sentence() {
        super::each_no_is_a_sentence().await;
    }

    #[wasm_bindgen_test]
    fn each_ability_has_one_row() {
        super::one_row_each();
    }
}

async fn found_as_expected() {
    let mut said = format!("what the app can do, built for: {:?}\n", host::HERE);
    let mut wrong = Vec::new();
    for (ability, columns) in EXPECTED {
        let found = host::found(*ability).await;
        let line = format!("{:<15} {}", format!("{ability:?}"), found.as_ref().map_or_else(|why| format!("no   {why}"), |()| "yes".to_string()));
        if found.is_ok() != columns[host::HERE as usize] {
            wrong.push(line.clone());
        }
        said += &format!("{line}\n");
    }
    // (A browser has no terminal to print to; its runner shows what a failed test said.)
    println!("{said}");
    assert!(wrong.is_empty(), "On {:?} the app does not do what crates/app/src/targets.rs expects. If that is meant, change its cell there. Found:\n{}", host::HERE, wrong.join("\n"));
}

async fn each_no_is_a_sentence() {
    for (ability, _) in EXPECTED {
        if let Err(why) = host::found(*ability).await {
            assert!(why.ends_with('.') && why.contains(' '), "{ability:?}: {why:?} is not a sentence");
        }
    }
}

fn one_row_each() {
    for (at, (ability, _)) in EXPECTED.iter().enumerate() {
        assert_eq!(EXPECTED.iter().position(|(other, _)| other == ability), Some(at), "{ability:?} is there twice");
    }
}
