//! The tool table: every tool an instance has, declared once. One record
//! says a tool's name, what the model reads about it, the values it takes,
//! and where the person is asked before each call.
//!
//! ```text
//!   TOOLS ──► cards(mode)    what the model is shown, for an instance in that mode
//!         ──► toolbox(mode)  the code that does each tool, on that mode's machine
//! ```
//!
//! | tool          | does                         | the person is asked first |
//! |---------------|------------------------------|---------------------------|
//! | `read`        | a file's lines, or a folder  | never |
//! | `write`       | a whole file                 | never |
//! | `edit`        | one place in a file          | never |
//! | `list-files`  | the names in a folder        | never |
//! | `run-command` | one shell command            | native and connect: yes. embedded: no |
//! | `artifact`    | a text the model keeps in front of itself | never |
//! | `app-tools`   | lists the app's own tools a model may call | never |
//! | `app-call`    | calls one of them            | by the tool it names: the app says, where the call is run (`app.rs`) |
//!
//! The tools are the same in every mode (`machine.rs`); only where they
//! take effect differs. So what the model reads is written to be true
//! everywhere, and a mode adds one sentence saying where the tool runs.
//!
//! Why `run-command` asks. On the person's own machine (native) a command
//! runs as the person, with all their rights: it can reach every file they
//! can, and the network. The person reading each command is the only guard,
//! exactly as for the desktop's `terminal` tool (`dry-agent`'s
//! `terminal.rs` says all of it). Through another dry (connect) the command
//! runs on a real machine too, so it asks as well. In a kernel of the
//! instance's own (embedded) a command reaches nothing outside the kernel,
//! so nobody is asked.
//!
//! A new tool is one more record here, its code (a `Tool`), and one more
//! `.with(..)` in `toolbox`. A test below fails when the three disagree.

use super::app::{AppCall, AppTools};
use super::artifact::ArtifactTool;
use super::card::{Card, Takes};
use super::machine_tools::{ListFiles, RunCommand};
use super::tool::Toolbox;
use crate::machine::Mode;

/// One tool, declared: everything about it but the code that does it.
pub struct Declared {
    /// Its name, as the model calls it.
    pub name: &'static str,
    /// What the model reads about it: true in every mode.
    pub about: &'static str,
    /// The values it takes.
    pub takes: &'static [Takes],
    /// One more sentence for the model, by mode: where the tool runs there.
    pub by_mode: &'static [(Mode, &'static str)],
    /// The modes in which the person is asked before each call.
    pub asks_in: &'static [Mode],
}

/// Reads a file, or lists a folder.
pub const READ: Declared = Declared {
    name: "read",
    about: "Reads a text file in the folder. Each line comes back with its number in front; the number is not part of the file. Give a folder's path (or leave path empty) to list what is in it. For a long file, read a part with from and lines.",
    takes: &[
        Takes { name: "path", about: "The file or folder, relative to the folder: notes.txt, src/main.rs", required: false },
        Takes { name: "from", about: "The first line to read, counted from 1", required: false },
        Takes { name: "lines", about: "How many lines to read", required: false },
    ],
    by_mode: &[],
    asks_in: &[],
};

/// Makes or replaces a whole file.
pub const WRITE: Declared = Declared {
    name: "write",
    about: "Makes a file in the folder with the text given, replacing the file if it is there. End the text with a line break. To change part of a file, use edit.",
    takes: &[
        Takes { name: "path", about: "The file, relative to the folder", required: true },
        Takes { name: "text", about: "The file's whole text", required: true },
    ],
    by_mode: &[],
    asks_in: &[],
};

/// Changes one place in a file.
pub const EDIT: Declared = Declared {
    name: "edit",
    about: "Changes one place in a file: the text `old`, which must be in the file exactly once, becomes `new`. Read the file first, and copy `old` from it exactly.",
    takes: &[
        Takes { name: "path", about: "The file, relative to the folder", required: true },
        Takes { name: "old", about: "The text to replace, exactly as it is in the file", required: true },
        Takes { name: "new", about: "The text to put in its place", required: true },
    ],
    by_mode: &[],
    asks_in: &[],
};

/// Lists the names in a folder of the machine.
pub const LIST_FILES: Declared = Declared {
    name: "list-files",
    about: "Lists the names in a folder, one a line; a folder's name ends in /.",
    takes: &[Takes { name: "path", about: "The folder, from your work folder: src. Left out: your work folder.", required: false }],
    by_mode: &[
        (Mode::Native, "The folder is on the person's own machine, inside your work folder."),
        (Mode::Embedded, "The folder is on a Linux machine of your own; a path from its top (/etc) is listed too."),
        (Mode::Connect, "The folder is on another machine, inside your work folder."),
    ],
    asks_in: &[],
};

/// Runs one shell command on the machine.
pub const RUN_COMMAND: Declared = Declared {
    name: "run-command",
    about: "Runs one shell command in your work folder and gives back its output and errors, then its exit code. A long output keeps its end, where errors are.",
    takes: &[Takes { name: "command", about: "The command, as typed in a terminal: wc -l notes.txt", required: true }],
    by_mode: &[
        (Mode::Native, "It runs on the person's own machine, as the person, so the person is asked before each command."),
        (Mode::Embedded, "It runs on a Linux machine of your own (Alpine, no network) that reaches nothing outside itself, so nobody is asked."),
        (Mode::Connect, "It runs on another machine, as the person there, so the person is asked before each command."),
    ],
    asks_in: &[Mode::Native, Mode::Connect],
};

/// Makes, replaces or removes an artifact (`artifact.rs`).
pub const ARTIFACT: Declared = Declared {
    name: "artifact",
    about: "Makes or replaces an artifact: a named text of yours, kept as artifacts/<name>.md in your folder. Every artifact is shown to you at every step, as it is then, so use one for what you must keep in sight: a plan, a list of what is done. An empty text removes it. A text of only the line `kind: clock` shows the date and time instead; `kind: file`, then a line `path: <file>` for each file, shows those files as they are now.",
    takes: &[
        Takes { name: "name", about: "The artifact's name, in lower-case letters, digits and dashes: plan", required: true },
        Takes { name: "text", about: "The artifact's whole text. Empty: remove the artifact.", required: true },
    ],
    by_mode: &[],
    asks_in: &[],
};

/// Lists the app's own tools a model may call (`app.rs`). An engine gets
/// it, and `app-call`, by naming `app` in its file.
pub const APP_TOOLS: Declared = Declared {
    name: "app-tools",
    about: "Lists the tools of the app you run in that you may call: those that change how it looks and is laid out (its themes, pets, pages and their parts, the page shown, the panes) and those that only look, one line each, marked where the person is asked first. Give `about` a tool's name, or one word such as theme, to get the matching tools whole, with every argument. Call it before app-call: the names and arguments are the app's own, and a guessed one is refused.",
    takes: &[Takes { name: "about", about: "A tool's name (save_theme), or one word to search by (theme). Left out: every tool, one line each.", required: false }],
    by_mode: &[],
    asks_in: &[],
};

/// Calls one of the app's own tools (`app.rs`). Whether the person is
/// asked first depends on the tool it names, so the app says, where the
/// call is run: this record's `asks_in` is empty.
pub const APP_CALL: Declared = Declared {
    name: "app-call",
    about: "Calls one of the app's own tools, by the name app-tools lists, with that tool's arguments in `with`. What comes back is the tool's own answer, or one sentence that says why it was not done, which you read and put right. A tool that writes a file the app is built from, or starts, stops or removes something, runs only after the person was shown what would change and said yes: a no comes back as a refusal, and a few tools are the person's alone and are always refused.",
    takes: &[
        Takes { name: "tool", about: "The tool's name, exactly as app-tools lists it: set_preferences", required: true },
        Takes { name: "with", about: "The tool's arguments, a JSON object with a value for each name: {\"theme\": \"Terminal\"}. Left out: no arguments.", required: false },
    ],
    by_mode: &[],
    asks_in: &[],
};

/// The values of the table that are a JSON object, not text: the tool, and
/// the value. (`Takes` says text, the common case.)
const OBJECTS: [(&str, &str); 1] = [(APP_CALL.name, "with")];

/// The table: every tool, in the order the model is shown them.
pub const TOOLS: [Declared; 8] = [READ, WRITE, EDIT, LIST_FILES, RUN_COMMAND, ARTIFACT, APP_TOOLS, APP_CALL];

impl Declared {
    /// Whether the person is asked before each call, in this mode.
    pub fn asks(&self, mode: Mode) -> bool {
        self.asks_in.contains(&mode)
    }

    /// What the model is shown of this tool, in this mode.
    pub fn card(&self, mode: Mode) -> Card {
        let here = self.by_mode.iter().find(|(named, _)| *named == mode);
        let about = match here {
            Some((_, more)) => format!("{} {more}", self.about),
            None => self.about.to_string(),
        };
        let mut card = Card::of_text(self.name, &about, self.takes);
        for (_, value) in OBJECTS.iter().filter(|(tool, _)| *tool == self.name) {
            card.takes["properties"][*value]["type"] = "object".into();
        }
        if self.asks(mode) { card.asking() } else { card }
    }
}

/// The card of every tool, for an instance in this mode.
pub fn cards(mode: Mode) -> Vec<Card> {
    TOOLS.iter().map(|tool| tool.card(mode)).collect()
}

/// The code of every tool, for an instance in this mode. A host runs a call
/// with `Toolbox::run_on`, on the machine of that mode.
pub fn toolbox(mode: Mode) -> Toolbox {
    Toolbox::of_files().with(ListFiles(mode)).with(RunCommand(mode)).with(ArtifactTool).with(AppTools).with(AppCall)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Call, Folder, Heard, MemoryFolder};
    use crate::machine::{Ended, MemoryMachine};
    use serde_json::{Value, json};

    /// A machine holding `notes.txt` and `src/main.rs`, whose shell knows
    /// `wc -l <file>` and `touch <file>`, and fails anything else.
    fn machine() -> MemoryMachine {
        let mut folder = MemoryFolder::default();
        folder.write("notes.txt", "one\ntwo\nthree\n").unwrap();
        folder.write("src/main.rs", "fn main() {}\n").unwrap();
        MemoryMachine::holding(folder).running(|command, folder| {
            if let Some(path) = command.strip_prefix("wc -l ") {
                return match folder.read(path) {
                    Ok(text) => (format!("{} {path}\n", text.lines().count()), Ended::Code(0)),
                    Err(why) => (format!("wc: {why}"), Ended::Code(1)),
                };
            }
            if let Some(path) = command.strip_prefix("touch ") {
                folder.write(path, "").unwrap();
                return (String::new(), Ended::Code(0));
            }
            (format!("sh: {command}: not found\n"), Ended::Code(127))
        })
    }

    /// Run one tool of a mode's toolbox on a machine: its words, and whether it failed.
    fn run(mode: Mode, tool: &str, with: Value, machine: &mut MemoryMachine) -> (String, bool) {
        let call = Call { id: "1".into(), name: tool.into(), with };
        match toolbox(mode).run_on(&call, machine) {
            Heard::CameBack { words, failed } => (words, failed),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn list_files_gives_the_names_in_a_folder_of_the_machine() {
        let mut machine = machine();
        assert_eq!(run(Mode::Native, "list-files", json!({}), &mut machine), ("notes.txt\nsrc/".into(), false));
        assert_eq!(run(Mode::Native, "list-files", json!({ "path": "src" }), &mut machine), ("main.rs".into(), false));
        assert_eq!(run(Mode::Native, "list-files", json!({}), &mut MemoryMachine::default()), ("(empty)".into(), false));
        assert_eq!(run(Mode::Native, "list-files", json!({ "path": "nope" }), &mut machine), ("list-files: nope: no such folder.".into(), true));
        assert_eq!(run(Mode::Native, "list-files", json!({ "path": "../x" }), &mut machine), ("list-files: ../x: `..` leads out of the folder.".into(), true));
    }

    #[test]
    fn run_command_gives_the_output_then_how_it_ended() {
        let mut machine = machine();
        assert_eq!(run(Mode::Native, "run-command", json!({ "command": "wc -l notes.txt" }), &mut machine), ("3 notes.txt\n[exit 0]".into(), false));
        assert_eq!(run(Mode::Native, "run-command", json!({ "command": "touch made.txt" }), &mut machine), ("[exit 0]".into(), false));
        assert!(machine.folder.is_there("made.txt"), "the command reached the machine's files");
        // A command that fails is a failed result, with its output and its code.
        // An output with no line break at its end gets one, before the last line.
        assert_eq!(run(Mode::Native, "run-command", json!({ "command": "wc -l nope.txt" }), &mut machine), ("wc: nope.txt: no such file.\n[exit 1]".into(), true));
        assert_eq!(run(Mode::Embedded, "run-command", json!({ "command": "fly" }), &mut machine), ("sh: fly: not found\n[exit 127]".into(), true));
        assert_eq!(run(Mode::Native, "run-command", json!({ "command": "  " }), &mut machine), ("run-command: give the command to run.".into(), true));
    }

    #[test]
    fn run_command_says_so_when_the_machine_runs_no_command_or_was_stopped() {
        let mut files_only = MemoryMachine::default();
        let (words, failed) = run(Mode::Native, "run-command", json!({ "command": "ls" }), &mut files_only);
        assert_eq!((words.as_str(), failed), ("run-command: Only files are here: no command can be run.", true));
        // Given only a folder (`Toolbox::run`), there is no machine to run on.
        let call = Call { id: "1".into(), name: "run-command".into(), with: json!({ "command": "ls" }) };
        let heard = toolbox(Mode::Native).run(&call, &mut MemoryFolder::default());
        assert_eq!(heard, Heard::CameBack { words: "run-command: Only files are here: no command can be run.".into(), failed: true });
        let mut stopped = MemoryMachine::default().running(|_, _| ("begun\n".into(), Ended::Stopped));
        assert_eq!(run(Mode::Native, "run-command", json!({ "command": "sleep 30" }), &mut stopped), ("begun\n[stopped by the person]".into(), true));
    }

    #[test]
    fn run_command_asks_the_person_on_their_own_machine_and_not_in_a_kernel_of_its_own() {
        assert!(RUN_COMMAND.card(Mode::Native).asks);
        assert!(!RUN_COMMAND.card(Mode::Embedded).asks);
        assert!(RUN_COMMAND.card(Mode::Connect).asks);
        // The same from the table, and from the code that does the tool.
        let asks = |cards: Vec<Card>| cards.into_iter().find(|card| card.name == "run-command").unwrap().asks;
        assert!(asks(cards(Mode::Native)) && asks(toolbox(Mode::Native).cards()));
        assert!(!asks(cards(Mode::Embedded)) && !asks(toolbox(Mode::Embedded).cards()));
        // No other tool asks, anywhere.
        for mode in Mode::ALL {
            let asking: Vec<String> = cards(mode).into_iter().filter(|card| card.asks).map(|card| card.name).collect();
            assert!(asking.iter().all(|name| name == "run-command"), "{mode:?}: {asking:?}");
        }
    }

    #[test]
    fn what_the_model_reads_names_a_linux_machine_only_where_there_is_one() {
        for mode in [Mode::Native, Mode::Connect] {
            for card in cards(mode) {
                let words = format!("{} {}", card.about, card.takes);
                assert!(!words.contains("Linux") && !words.contains("Alpine") && !words.contains("/etc"), "{mode:?} {}: {words}", card.name);
            }
        }
        assert!(RUN_COMMAND.card(Mode::Native).about.ends_with("the person is asked before each command."));
        assert!(RUN_COMMAND.card(Mode::Embedded).about.contains("a Linux machine of your own (Alpine, no network)"));
        assert!(LIST_FILES.card(Mode::Embedded).about.contains("a Linux machine of your own"));
        // What is true everywhere is said everywhere, first.
        for mode in Mode::ALL {
            assert!(RUN_COMMAND.card(mode).about.starts_with(RUN_COMMAND.about), "{mode:?}");
            assert_eq!(RUN_COMMAND.card(mode).takes["required"], json!(["command"]));
        }
    }

    #[test]
    fn the_table_and_the_toolbox_have_the_same_tools_with_the_same_cards() {
        let names: Vec<&str> = TOOLS.iter().map(|tool| tool.name).collect();
        assert_eq!(names, ["read", "write", "edit", "list-files", "run-command", "artifact", "app-tools", "app-call"]);
        for mode in Mode::ALL {
            assert_eq!(toolbox(mode).cards(), cards(mode), "{mode:?}");
        }
    }

    #[test]
    fn a_file_tool_has_one_card_whatever_the_mode() {
        let files = Toolbox::of_files().cards();
        for mode in Mode::ALL {
            assert_eq!(cards(mode)[..3], files[..], "{mode:?}");
        }
        assert_eq!(files[0].takes["properties"]["from"]["description"], "The first line to read, counted from 1");
    }

    /// The two ways to the app's tools read the same in every mode, never
    /// ask by their card (the app says which tool asks, where the call is
    /// run), and `app-call` takes its tool's arguments as an object.
    #[test]
    fn the_two_app_tools_have_one_card_whatever_the_mode_and_take_what_they_say() {
        for mode in Mode::ALL {
            assert_eq!(APP_TOOLS.card(mode), APP_TOOLS.card(Mode::Native), "{mode:?}");
            assert_eq!(APP_CALL.card(mode), APP_CALL.card(Mode::Native), "{mode:?}");
            assert!(!APP_TOOLS.card(mode).asks && !APP_CALL.card(mode).asks, "{mode:?}");
        }
        let (list, call) = (APP_TOOLS.card(Mode::Native), APP_CALL.card(Mode::Native));
        assert_eq!(list.takes["required"], json!([]));
        assert_eq!(list.takes["properties"]["about"]["type"], "string");
        assert_eq!(call.takes["required"], json!(["tool"]));
        assert_eq!((call.takes["properties"]["tool"]["type"].as_str(), call.takes["properties"]["with"]["type"].as_str()), (Some("string"), Some("object")));
        // Each says what it does, when to use it and what comes back, in three sentences.
        for card in [&list, &call] {
            assert_eq!(card.about.matches(". ").count() + 1, 3, "{}: {}", card.name, card.about);
        }
        assert!(list.about.contains("Call it before app-call") && call.about.contains("by the name app-tools lists"));
        assert!(call.about.contains("only after the person was shown what would change and said yes") && call.about.contains("the person's alone"));
    }

    /// An artifact is a file of the folder, so the tool is the same in
    /// every mode and on any machine, and its words name no machine.
    #[test]
    fn the_artifact_tool_works_on_a_machines_files_and_says_the_same_in_every_mode() {
        let mut machine = machine();
        assert_eq!(run(Mode::Native, "artifact", json!({ "name": "plan", "text": "1. read" }), &mut machine), ("Saved the artifact plan (7 characters).".into(), false));
        assert_eq!(machine.folder.read("artifacts/plan.md").unwrap(), "1. read");
        assert_eq!(run(Mode::Embedded, "artifact", json!({ "name": "plan", "text": "" }), &mut machine), ("Removed the artifact plan.".into(), false));
        for mode in Mode::ALL {
            assert_eq!(ARTIFACT.card(mode).about, ARTIFACT.about, "{mode:?}");
            assert_eq!(ARTIFACT.card(mode).takes["required"], json!(["name", "text"]));
        }
        // It says where an artifact is kept, and that is where the tool keeps it.
        assert!(ARTIFACT.about.contains(&format!("{}/<name>.md", crate::engine::artifact::FOLDER)));
    }
}
