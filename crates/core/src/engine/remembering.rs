//! Remembering: a folder that keeps what each file was before the engine
//! first changed it, so the person can be shown what changed.
//!
//! ```text
//!   write tool ──► Remembering ──► DiskFolder (or MemoryFolder)
//!                      │ the first write to a path, and only that one:
//!                      └─► Originals.keep("notes.txt", what is there now)
//! ```
//!
//! (Java: the decorator pattern. `Remembering` implements `Folder` and wraps
//! another `Folder`: the tools are given the wrapper, and neither they nor
//! the folder inside know of it. `Originals` is the interface of wherever a
//! host keeps the originals: always outside the folder, so the engine can
//! never reach them.)
//!
//! An original is kept *before* the file is written: when it cannot be kept,
//! the file is not written either, so no change is ever made that cannot be
//! shown. A command (the `terminal` tool, `run-command`) reaches the disk
//! directly, not through a `Folder`, so what it changes is not seen here.
//!
//! A host whose tools work on a `Machine` wraps the machine the same way:
//!
//! ```text
//!   write tool ──► Ask::Write ──► RememberingMachine ──► the machine
//!                                      │ a write is done through `Remembering`, as above
//!   run-command ─► Ask::Run ───────────┴─► every other ask goes on as it is
//! ```

use super::tool::Folder;
use crate::machine::{Answer, Ask, Machine, MachineFolder};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The largest file whose text is kept as an original, in bytes. Of a larger
/// one only the fact is kept: it was there, and it was changed.
pub const MOST_ORIGINAL: usize = 256 * 1024;

/// What was at a path before the engine first wrote there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Original {
    /// Nothing: the file is new.
    Nothing,
    /// A text file: its whole text.
    Text(String),
    /// A file whose text is not kept, and why, in a sentence.
    NotKept(String),
}

impl Original {
    /// What is at a path now, as an original is kept.
    pub fn at(folder: &dyn Folder, path: &str) -> Original {
        if !folder.is_there(path) {
            return Original::Nothing;
        }
        match folder.read(path) {
            Ok(text) if text.len() > MOST_ORIGINAL => Original::NotKept(format!("{path} is larger than {} KB.", MOST_ORIGINAL / 1024)),
            Ok(text) => Original::Text(text),
            Err(why) => Original::NotKept(why),
        }
    }
}

/// Where the originals are kept. One path has one original: the first.
// (`: Send`: it travels with the folder, which may be handed to another thread.)
pub trait Originals: Send {
    /// Whether this path has an original already.
    fn holds(&self, path: &str) -> Result<bool, String>;
    /// Keep what was at this path.
    fn keep(&mut self, path: &str, original: &Original) -> Result<(), String>;
    /// Let go of this path's original: nothing was changed there after all.
    fn forget(&mut self, path: &str) -> Result<(), String>;
}

/// A folder that remembers: every call goes on to the folder inside, and
/// the first write to a path keeps what was there.
// (`'a`: it only borrows the two, for one tool call; it cannot outlive them.)
pub struct Remembering<'a> {
    folder: &'a mut dyn Folder,
    originals: &'a mut dyn Originals,
}

impl<'a> Remembering<'a> {
    /// The folder given, with its originals kept in `originals`.
    pub fn new(folder: &'a mut dyn Folder, originals: &'a mut dyn Originals) -> Remembering<'a> {
        Remembering { folder, originals }
    }
}

impl Folder for Remembering<'_> {
    fn read(&self, path: &str) -> Result<String, String> {
        self.folder.read(path)
    }

    fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
        let name = self.folder.one_name(path)?;
        if self.originals.holds(&name)? {
            return self.folder.write(path, text);
        }
        let original = Original::at(self.folder, &name);
        self.originals.keep(&name, &original).map_err(|why| format!("{path}: not written, because what was there could not be kept: {why}"))?;
        let written = self.folder.write(path, text);
        // A write that was refused changed nothing, so nothing is to be
        // remembered. One that broke off part-way did change the file.
        if written.is_err() && Original::at(self.folder, &name) == original {
            self.originals.forget(&name)?;
        }
        written
    }

    fn names(&self, path: &str) -> Option<Vec<String>> {
        self.folder.names(path)
    }

    fn is_there(&self, path: &str) -> bool {
        self.folder.is_there(path)
    }

    fn one_name(&self, path: &str) -> Result<String, String> {
        self.folder.one_name(path)
    }
}

/// A machine that remembers: every ask goes on to the machine inside, and
/// the first write to a path keeps what was there, exactly as `Remembering`
/// does for a folder. What a command changes is not kept.
pub struct RememberingMachine<'a> {
    machine: &'a mut dyn Machine,
    originals: &'a mut dyn Originals,
}

impl<'a> RememberingMachine<'a> {
    /// The machine given, with the originals of its files kept in `originals`.
    pub fn new(machine: &'a mut dyn Machine, originals: &'a mut dyn Originals) -> RememberingMachine<'a> {
        RememberingMachine { machine, originals }
    }
}

impl Machine for RememberingMachine<'_> {
    fn answer(&mut self, ask: Ask) -> Answer {
        match ask {
            Ask::Write { path, text } => {
                // (`&mut *self.machine`: lend the machine on for this one write.)
                let mut files = MachineFolder::new(&mut *self.machine);
                match Remembering::new(&mut files, &mut *self.originals).write(&path, &text) {
                    Ok(()) => Answer::Written,
                    Err(why) => Answer::Refused { why },
                }
            }
            other => self.machine.answer(other),
        }
    }
}

/// Originals held in memory for one tool call: what a browser page uses
/// (its store is in memory too, and is saved afterwards), and the tests.
#[derive(Debug, Default)]
pub struct InMemory {
    /// The paths that had an original before this call.
    pub known: Vec<String>,
    /// The originals kept in this call, by path.
    pub new: BTreeMap<String, Original>,
}

impl Originals for InMemory {
    fn holds(&self, path: &str) -> Result<bool, String> {
        Ok(self.new.contains_key(path) || self.known.iter().any(|known| known == path))
    }

    fn keep(&mut self, path: &str, original: &Original) -> Result<(), String> {
        self.new.insert(path.to_string(), original.clone());
        Ok(())
    }

    fn forget(&mut self, path: &str) -> Result<(), String> {
        self.new.remove(path);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Call, Heard, MemoryFolder, Toolbox, declaration};
    use crate::machine::{Ended, MemoryMachine, Mode};
    use serde_json::json;

    fn folder() -> MemoryFolder {
        let mut folder = MemoryFolder::default();
        folder.write("notes.txt", "one\ntwo\n").unwrap();
        folder.write("src/main.rs", "fn main() {}\n").unwrap();
        folder
    }

    #[test]
    fn only_the_first_write_keeps_what_was_there() {
        let (mut folder, mut originals) = (folder(), InMemory::default());
        let mut remembering = Remembering::new(&mut folder, &mut originals);
        remembering.write("notes.txt", "first\n").unwrap();
        remembering.write("./notes.txt", "second\n").unwrap();
        assert_eq!(remembering.read("notes.txt").unwrap(), "second\n");
        assert_eq!(originals.new, BTreeMap::from([("notes.txt".to_string(), Original::Text("one\ntwo\n".into()))]));
    }

    #[test]
    fn a_path_known_from_an_earlier_call_keeps_its_first_original() {
        let (mut folder, mut originals) = (folder(), InMemory { known: vec!["notes.txt".into()], ..InMemory::default() });
        Remembering::new(&mut folder, &mut originals).write("notes.txt", "later\n").unwrap();
        assert!(originals.new.is_empty());
    }

    #[test]
    fn a_new_file_is_remembered_as_nothing_and_an_edit_is_remembered_too() {
        let (mut folder, mut originals) = (folder(), InMemory::default());
        let mut remembering = Remembering::new(&mut folder, &mut originals);
        remembering.write("new/a.txt", "x\n").unwrap();
        let edit = Call { id: "1".into(), name: "edit".into(), with: json!({ "path": "src/main.rs", "old": "{}", "new": "{ run() }" }) };
        assert!(matches!(Toolbox::of_files().run(&edit, &mut remembering), Heard::CameBack { failed: false, .. }));
        assert_eq!(originals.new.get("new/a.txt"), Some(&Original::Nothing));
        assert_eq!(originals.new.get("src/main.rs"), Some(&Original::Text("fn main() {}\n".into())));
    }

    #[test]
    fn a_refused_write_remembers_nothing() {
        let (mut folder, mut originals) = (folder(), InMemory::default());
        let mut remembering = Remembering::new(&mut folder, &mut originals);
        for path in ["src", "../secret", "/etc/passwd", "notes.txt/inner", ""] {
            assert!(remembering.write(path, "x").is_err(), "{path}");
        }
        assert!(originals.new.is_empty(), "{originals:?}");
    }

    #[test]
    fn of_a_very_large_file_only_the_fact_is_kept() {
        let (mut folder, mut originals) = (folder(), InMemory::default());
        folder.write("large.log", &"x".repeat(MOST_ORIGINAL + 1)).unwrap();
        Remembering::new(&mut folder, &mut originals).write("large.log", "short\n").unwrap();
        assert_eq!(originals.new.get("large.log"), Some(&Original::NotKept("large.log is larger than 256 KB.".into())));
    }

    /// Originals on a disk that is full.
    struct Full;

    impl Originals for Full {
        fn holds(&self, _: &str) -> Result<bool, String> {
            Ok(false)
        }
        fn keep(&mut self, _: &str, _: &Original) -> Result<(), String> {
            Err("the disk is full".into())
        }
        fn forget(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn a_file_whose_original_cannot_be_kept_is_not_written() {
        let mut folder = folder();
        let refused = Remembering::new(&mut folder, &mut Full).write("notes.txt", "lost").unwrap_err();
        assert_eq!(refused, "notes.txt: not written, because what was there could not be kept: the disk is full");
        assert_eq!(folder.read("notes.txt").unwrap(), "one\ntwo\n");
    }

    #[test]
    fn a_machine_remembers_what_its_file_tools_change_and_not_what_a_command_does() {
        let mut machine = MemoryMachine::holding(folder()).running(|_, folder| {
            folder.write("by-command.txt", "y\n").unwrap();
            (String::new(), Ended::Code(0))
        });
        let mut originals = InMemory::default();
        let tools = declaration::toolbox(Mode::Native);
        let calls = [
            ("write", json!({ "path": "notes.txt", "text": "first\n" })),
            ("edit", json!({ "path": "./notes.txt", "old": "first", "new": "second" })),
            ("write", json!({ "path": "new/a.txt", "text": "x\n" })),
            ("run-command", json!({ "command": "make by-command.txt" })),
        ];
        for (name, with) in calls {
            let call = Call { id: "1".into(), name: name.into(), with };
            let heard = tools.run_on(&call, &mut RememberingMachine::new(&mut machine, &mut originals));
            assert!(matches!(heard, Heard::CameBack { failed: false, .. }), "{name}: {heard:?}");
        }
        // A write that is refused is told as it was, and remembers nothing.
        let refused = Call { id: "1".into(), name: "write".into(), with: json!({ "path": "../secret", "text": "x" }) };
        let heard = tools.run_on(&refused, &mut RememberingMachine::new(&mut machine, &mut originals));
        assert_eq!(heard, Heard::CameBack { words: "../secret: `..` leads out of the folder.".into(), failed: true });

        assert_eq!(machine.folder.read("notes.txt").unwrap(), "second\n");
        assert!(machine.folder.is_there("by-command.txt"));
        let kept = BTreeMap::from([("new/a.txt".to_string(), Original::Nothing), ("notes.txt".to_string(), Original::Text("one\ntwo\n".into()))]);
        assert_eq!(originals.new, kept);
    }
}
