//! The two tools that need the machine itself, not only its files:
//! `list-files` and `run-command`. Each is two small steps around one ask:
//!
//! ```text
//!   { "command": "wc -l notes.txt" }
//!        │ ask:   what to ask the machine, or why the call cannot be done
//!        ▼
//!   Ask::Run { command } ──► the machine ──► Answer::Ran { output, ended }
//!        │ told:  what the model is told came back
//!        ▼
//!   "       3 notes.txt\n[exit 0]"     exit 0: Ok, anything else: Err
//! ```
//!
//! The two steps decide and do nothing, so they are the same in every mode.
//! A host whose machine answers at once calls `Tool::run_on`, which does
//! both around `Machine::answer`. A host that must wait for its machine (a
//! page, a client) can take the first step, await the answer, and take the
//! second.
//!
//! Whether the person is asked before a command is not decided here: the
//! tool's card says it, by mode (`declaration.rs`), and the engine asks
//! before the tool is ever run.

use super::card::Card;
use super::declaration::{LIST_FILES, RUN_COMMAND};
use super::tool::{Folder, Tool};
use crate::machine::{Answer, Ask, Machine, Mode, answer_from_folder, why_not};
use serde_json::Value;

/// Lists the names in a folder of the machine. The mode only chooses the
/// words on its card.
pub struct ListFiles(pub Mode);

impl ListFiles {
    /// What to ask the machine for this call.
    pub fn ask(with: &Value) -> Ask {
        Ask::List { path: with["path"].as_str().unwrap_or_default().to_string() }
    }

    /// What the model is told, from the machine's answer.
    pub fn told(answer: Answer) -> Result<String, String> {
        match answer {
            Answer::Names { names } if names.is_empty() => Ok("(empty)".to_string()),
            Answer::Names { names } => Ok(names.join("\n")),
            other => Err(format!("{}: {}", LIST_FILES.name, why_not(other))),
        }
    }
}

impl Tool for ListFiles {
    fn name(&self) -> &'static str {
        LIST_FILES.name
    }

    fn card(&self) -> Card {
        LIST_FILES.card(self.0)
    }

    /// Given only a folder, the folder's own names are listed.
    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String> {
        ListFiles::told(answer_from_folder(folder, ListFiles::ask(with)))
    }

    fn run_on(&self, with: &Value, machine: &mut dyn Machine) -> Result<String, String> {
        ListFiles::told(machine.answer(ListFiles::ask(with)))
    }
}

/// Runs one shell command on the machine. The mode only chooses the words
/// on its card, and whether the card asks the person first.
pub struct RunCommand(pub Mode);

impl RunCommand {
    /// What to ask the machine for this call, or why the call cannot be done.
    pub fn ask(with: &Value) -> Result<Ask, String> {
        let command = with["command"].as_str().unwrap_or_default();
        if command.trim().is_empty() {
            return Err(format!("{}: give the command to run.", RUN_COMMAND.name));
        }
        Ok(Ask::Run { command: command.to_string() })
    }

    /// What the model is told, from the machine's answer: the output, then
    /// how the command ended. `Err` when it did not end with exit code 0.
    pub fn told(answer: Answer) -> Result<String, String> {
        let (mut shown, ended) = match answer {
            Answer::Ran { output, ended } => (output, ended),
            other => return Err(format!("{}: {}", RUN_COMMAND.name, why_not(other))),
        };
        // The last line says how it ended, on a line of its own.
        if !shown.is_empty() && !shown.ends_with('\n') {
            shown.push('\n');
        }
        shown.push_str(&ended.line());
        if ended.worked() { Ok(shown) } else { Err(shown) }
    }
}

impl Tool for RunCommand {
    fn name(&self) -> &'static str {
        RUN_COMMAND.name
    }

    fn card(&self) -> Card {
        RUN_COMMAND.card(self.0)
    }

    /// Given only a folder, there is no machine to run a command on, and
    /// the model is told so.
    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String> {
        RunCommand::told(answer_from_folder(folder, RunCommand::ask(with)?))
    }

    fn run_on(&self, with: &Value, machine: &mut dyn Machine) -> Result<String, String> {
        RunCommand::told(machine.answer(RunCommand::ask(with)?))
    }
}
