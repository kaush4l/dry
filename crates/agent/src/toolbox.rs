//! The tools this host offers: the tool table's tools for the native mode,
//! from the core, and the terminal. The one place the terminal program and
//! the app both get their tools from, so the two never offer different tools.
//!
//! | tool | from | asks the person first |
//! |---|---|---|
//! | `read` | core | no |
//! | `write` | core | no |
//! | `edit` | core | no |
//! | `list-files` | core | no |
//! | `run-command` | core, answered by `machine.rs` | yes |
//! | `artifact` | core | no |
//! | `app-tools`, `app-call` | core; here they say there is no app to call (`dry_core::engine::app`) | no |
//! | `terminal` | `terminal.rs` | yes |
//!
//! `run-command` and `terminal` now do the same thing here: one shell
//! command in the folder, after a yes, by the same runner
//! (`terminal::run_in`). `run-command` is the one every mode has;
//! `terminal` is kept for now, for the engines and runs that name it.
//!
//! A host runs a call with `Toolbox::run_on`, on a `NativeMachine` rooted
//! at the same folder: `run-command` needs the machine, not only its files.

use crate::stop::Stop;
use crate::terminal::Terminal;
use dry_core::engine::{Toolbox, declaration};
use dry_core::machine::Mode;
use std::path::Path;

/// Every tool this host offers, for an engine working in `folder`. The
/// terminal's commands run there, and end when `stop` is set.
pub fn toolbox(folder: &Path, stop: Stop) -> Toolbox {
    declaration::toolbox(Mode::Native).with(Terminal::new(folder, stop))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_host_offers_the_file_tools_and_the_terminal_which_asks() {
        let cards = toolbox(Path::new("."), Stop::new()).cards();
        for name in ["read", "write", "edit", "terminal"] {
            assert!(cards.iter().any(|card| card.name == name), "{name}");
        }
        // A tool added later leaves this test as it is; the terminal must ask.
        assert!(cards.iter().any(|card| card.name == "terminal" && card.asks));
    }

    #[test]
    fn the_host_offers_the_tables_tools_for_this_machine_and_a_command_asks() {
        let cards = toolbox(Path::new("."), Stop::new()).cards();
        let names: Vec<&str> = cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["read", "write", "edit", "list-files", "run-command", "artifact", "app-tools", "app-call", "terminal"]);
        assert_eq!(cards[..8], declaration::cards(Mode::Native)[..]);
        // On the person's own machine, both tools that run a command ask first.
        let asking: Vec<&str> = cards.iter().filter(|card| card.asks).map(|card| card.name.as_str()).collect();
        assert_eq!(asking, ["run-command", "terminal"]);
    }
}
