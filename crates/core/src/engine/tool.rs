//! Tools: what an engine can do besides talk. A `Tool` is one thing it can
//! do; a `Folder` is the files it may do it to; a `Toolbox` is the tools
//! one host offers.
//!
//! ```text
//!   Toolbox::run(call, folder)     ──► Tool::run(values, folder)      a host that has only files
//!   Toolbox::run_on(call, machine) ──► Tool::run_on(values, machine)  a host that has a machine
//!                                        │ unless the tool has its own:
//!                                        └─► Tool::run(values, the machine's files as a Folder)
//! ```
//!
//! (Java: `Tool` and `Folder` are interfaces. `ReadFile`, `WriteFile` and
//! `EditFile` are classes that work on any `Folder`: a folder on disk, the
//! browser's storage, a machine's files (`MachineFolder`), or the
//! `MemoryFolder` here that the tests use. A new tool is a new class added
//! to a toolbox with `.with(..)`; the engine is not touched. Three other
//! places name a tool, each by hand: its record in the tool table
//! (`declaration.rs`), the `## tools` list of each engine that uses it,
//! and, when the owner wants it there, the tool list in that engine's
//! prompt. A new tool kept in this file is also added to the `pub use`
//! line in `mod.rs`.)
//!
//! The three file tools live here, in the core, because they only decide
//! *what* to read or write; the `Folder` they are given does it. A tool
//! that needs more than files asks a `Machine` (`machine.rs`): the two in
//! `machine_tools.rs` do, and so run wherever a machine answers. The
//! desktop's older `terminal` tool starts a shell itself, and lives with
//! its host.

use super::card::Card;
use super::declaration::{EDIT, READ, WRITE};
use super::run::{Call, Heard};
use crate::machine::{Machine, MachineFolder, Mode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The most a tool gives back to the model, in bytes. More is cut, and the
/// model is told, so one large file cannot fill the model's window.
pub const MOST_BACK: usize = 48 * 1024;

/// The files one instance may touch. Every path is relative to the
/// folder: `notes.txt`, `src/main.rs`. An implementation refuses any path
/// that leads outside it.
// (`: Send`: every folder may be handed to another thread, as an app does
// when it runs steps in the background.)
pub trait Folder: Send {
    /// A file's text.
    fn read(&self, path: &str) -> Result<String, String>;
    /// Make or replace a file, and the folders on the way to it.
    fn write(&mut self, path: &str, text: &str) -> Result<(), String>;
    /// The names directly inside a folder (`""`: the top), a folder's name
    /// ending in `/`. `None` when the path is not a folder.
    fn names(&self, path: &str) -> Option<Vec<String>>;
    /// Whether anything is at this path, even what `read` cannot give (a
    /// picture, a very large file). False for a path that is refused.
    fn is_there(&self, path: &str) -> bool;
    /// The one name of the file a path names, so two ways to write one path
    /// (`./a.txt`, `a.txt`) are known as one file. Refused as `read` refuses.
    // (A method with a body in a trait: Java's `default` method. A folder
    // that can name one file in more ways, as a disk can, has its own.)
    fn one_name(&self, path: &str) -> Result<String, String> {
        Ok(path_parts(path)?.join("/"))
    }
}

/// One thing an engine can do.
// (`: Send`: every tool may be handed to another thread, for the same reason.)
pub trait Tool: Send {
    /// Its name, as the model calls it: `read`.
    fn name(&self) -> &'static str;
    /// What the model is shown, and what a call is checked against.
    fn card(&self) -> Card;
    /// Do it. `Ok` is what the model is told came back; `Err` is why it did
    /// not work, also told to the model. A tool that touches no files
    /// ignores the folder.
    // (`&mut dyn Folder`: any class that implements `Folder`, picked while
    // the program runs, as a Java parameter typed by an interface.)
    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String>;
    /// Do it on a machine. A tool that only reads and writes files leaves
    /// this as it is: it is given the machine's files as its folder. A tool
    /// that needs the machine itself, to run a command there, has its own.
    fn run_on(&self, with: &Value, machine: &mut dyn Machine) -> Result<String, String> {
        self.run(with, &mut MachineFolder::new(machine))
    }
}

/// The tools one host offers.
#[derive(Default)]
pub struct Toolbox {
    // (`Box<dyn Tool>`: a tool of any class, kept on the heap; as Java's `List<Tool>`.)
    tools: Vec<Box<dyn Tool>>,
}

impl Toolbox {
    /// The three file tools: what every host can offer.
    pub fn of_files() -> Toolbox {
        Toolbox::default().with(ReadFile).with(WriteFile).with(EditFile)
    }

    /// The same toolbox with one more tool. (Chained: `toolbox.with(a).with(b)`.)
    // (`impl Tool + 'static`: any class that implements `Tool` and borrows nothing.)
    pub fn with(mut self, tool: impl Tool + 'static) -> Toolbox {
        self.tools.push(Box::new(tool));
        self
    }

    /// Every tool's card, for the engine.
    pub fn cards(&self) -> Vec<Card> {
        self.tools.iter().map(|tool| tool.card()).collect()
    }

    /// Do one call, and say what the run should hear. Never fails: a tool
    /// that is not here, or that did not work, is a result the model reads.
    pub fn run(&self, call: &Call, folder: &mut dyn Folder) -> Heard {
        self.heard(call, |tool| tool.run(&call.with, folder))
    }

    /// As `run`, on a machine: for a host whose tools may need more than
    /// files (`run-command`). The file tools work on the machine's files.
    pub fn run_on(&self, call: &Call, machine: &mut dyn Machine) -> Heard {
        self.heard(call, |tool| tool.run_on(&call.with, machine))
    }

    /// Find the tool a call names and do it with `run`; what the run should hear.
    // (`impl FnOnce(..)`: a small function given by the caller, called once.)
    fn heard(&self, call: &Call, run: impl FnOnce(&dyn Tool) -> Result<String, String>) -> Heard {
        // (`let ... else`: take the tool when it is found; otherwise run the
        // `else` block, which must return.)
        let Some(tool) = self.tools.iter().find(|tool| tool.name() == call.name) else {
            return Heard::CameBack { words: format!("This host has no tool named {}.", call.name), failed: true };
        };
        match run(tool.as_ref()) {
            Ok(words) => Heard::CameBack { words: cut_to_most(words), failed: false },
            Err(problem) => Heard::CameBack { words: cut_to_most(problem), failed: true },
        }
    }
}

/// The words, cut to the most a tool gives back, saying so when cut.
pub fn cut_to_most(mut words: String) -> String {
    if words.len() <= MOST_BACK {
        return words;
    }
    let total = words.len();
    // A cut must fall between two characters, never inside one.
    let mut end = MOST_BACK;
    while !words.is_char_boundary(end) {
        end -= 1;
    }
    words.truncate(end);
    words.push_str(&format!("\n[cut here: {total} bytes in all, the first {end} shown]"));
    words
}

/// The parts of a path inside a folder, or why it is refused: an absolute
/// path, a drive, or `..` could lead out of the folder. Every `Folder`
/// checks its paths with this one rule.
///
/// A colon is otherwise allowed: `a:b.txt` is an ordinary file name on a
/// Mac or Linux. Only a drive at the start (`C:\`) is refused.
pub fn path_parts(path: &str) -> Result<Vec<&str>, String> {
    if path.starts_with('/') || path.starts_with('\\') || starts_with_a_drive(path) {
        return Err(format!("{path}: give a path inside the folder, such as notes.txt, not one from the top of the disk."));
    }
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|part| !part.is_empty() && *part != ".").collect();
    if parts.contains(&"..") {
        return Err(format!("{path}: `..` leads out of the folder."));
    }
    Ok(parts)
}

/// Whether a path starts with a drive: one letter and a colon, then the
/// end or a slash (`C:`, `C:\x`, `d:/x`). A name such as `a:b.txt`, with
/// no slash after the colon, is a file name, not a drive.
fn starts_with_a_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    // (`get(..2)`: the first two bytes, or `None` when the path is shorter.
    // `Some([letter, b':'])` matches two bytes whose second is a colon, and
    // names the first `letter`.)
    let Some([letter, b':']) = bytes.get(..2) else {
        return false;
    };
    let after = bytes.get(2);
    letter.is_ascii_alphabetic() && matches!(after, None | Some(b'/' | b'\\'))
}

/// A text value a call gave, or `""`.
// (`'a`: the text returned lives inside `with`, so it lasts as long as `with` does.)
fn text<'a>(with: &'a Value, name: &str) -> &'a str {
    with[name].as_str().unwrap_or_default()
}

/// A whole number a call gave, as a number or as text (models send both).
fn number(with: &Value, name: &str) -> Option<usize> {
    match &with[name] {
        // (`try_from`: a number too big for this machine's whole numbers is no number.)
        Value::Number(number) => number.as_u64().and_then(|number| usize::try_from(number).ok()),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// Reads a file, or lists a folder.
pub struct ReadFile;

impl Tool for ReadFile {
    fn name(&self) -> &'static str {
        READ.name
    }

    fn card(&self) -> Card {
        // (A file tool's card is the same in every mode; any mode will do.)
        READ.card(Mode::Native)
    }

    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String> {
        let path = text(with, "path");
        if let Some(names) = folder.names(path) {
            return Ok(if names.is_empty() { "The folder is empty.".to_string() } else { names.join("\n") });
        }
        let file = folder.read(path)?;
        let from = number(with, "from").unwrap_or(1).max(1);
        let lines = number(with, "lines").unwrap_or(usize::MAX).max(1);
        let shown: Vec<String> =
            file.lines().enumerate().skip(from - 1).take(lines).map(|(index, line)| format!("{:>4}  {line}", index + 1)).collect();
        if shown.is_empty() {
            return Ok(format!("{path} has {} lines; none from line {from}.", file.lines().count()));
        }
        Ok(shown.join("\n"))
    }
}

/// Makes or replaces a whole file.
pub struct WriteFile;

impl Tool for WriteFile {
    fn name(&self) -> &'static str {
        WRITE.name
    }

    fn card(&self) -> Card {
        // (A file tool's card is the same in every mode; any mode will do.)
        WRITE.card(Mode::Native)
    }

    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String> {
        let (path, new) = (text(with, "path"), text(with, "text"));
        folder.write(path, new)?;
        Ok(format!("Wrote {path}: {} lines.", new.lines().count()))
    }
}

/// Changes one place in a file.
pub struct EditFile;

impl Tool for EditFile {
    fn name(&self) -> &'static str {
        EDIT.name
    }

    fn card(&self) -> Card {
        // (A file tool's card is the same in every mode; any mode will do.)
        EDIT.card(Mode::Native)
    }

    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String> {
        let (path, old, new) = (text(with, "path"), text(with, "old"), text(with, "new"));
        if old.is_empty() {
            return Err("edit: `old` is empty. Give the text to replace.".to_string());
        }
        let file = folder.read(path)?;
        match file.matches(old).count() {
            0 => Err(format!("edit: `old` is not in {path}. Read the file and copy the text exactly, spaces included.")),
            1 => {
                folder.write(path, &file.replacen(old, new, 1))?;
                Ok(format!("Edited {path}."))
            }
            times => Err(format!("edit: `old` is in {path} {times} times. Give more of the text around it, so it is there once.")),
        }
    }
}

/// A folder kept in memory: each file's path and text. The tests' folder,
/// and the folder of an instance in a browser, where it is saved as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryFolder {
    pub files: BTreeMap<String, String>,
}

impl Folder for MemoryFolder {
    fn read(&self, path: &str) -> Result<String, String> {
        let path = path_parts(path)?.join("/");
        self.files.get(&path).cloned().ok_or_else(|| format!("{path}: no such file."))
    }

    fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
        let parts = path_parts(path)?;
        let path = parts.join("/");
        if path.is_empty() {
            return Err("write: give the file's path.".to_string());
        }
        if self.names(&path).is_some() {
            return Err(format!("{path} is a folder."));
        }
        // A folder on the way to the file must not already be a file.
        for end in 1..parts.len() {
            let above = parts[..end].join("/");
            if self.files.contains_key(&above) {
                return Err(format!("{above} is a file, so it cannot hold {path}."));
            }
        }
        self.files.insert(path, text.to_string());
        Ok(())
    }

    fn names(&self, path: &str) -> Option<Vec<String>> {
        let inside = path_parts(path).ok()?.join("/");
        let prefix = if inside.is_empty() { String::new() } else { format!("{inside}/") };
        let mut names: Vec<String> = Vec::new();
        for file in self.files.keys().filter_map(|file| file.strip_prefix(&prefix)) {
            // A file deeper down shows as its first folder, once.
            let name = match file.split_once('/') {
                Some((folder, _)) => format!("{folder}/"),
                None => file.to_string(),
            };
            if !names.contains(&name) {
                names.push(name);
            }
        }
        // The top is a folder even when empty; any other path only when it holds something.
        if inside.is_empty() || !names.is_empty() { Some(names) } else { None }
    }

    fn is_there(&self, path: &str) -> bool {
        self.read(path).is_ok() || self.names(path).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder() -> MemoryFolder {
        let mut folder = MemoryFolder::default();
        folder.write("notes.txt", "one\ntwo\nthree\n").unwrap();
        folder.write("src/main.rs", "fn main() {}\n").unwrap();
        folder
    }

    fn run(tool: &str, with: Value, folder: &mut MemoryFolder) -> (String, bool) {
        let call = Call { id: "1".into(), name: tool.into(), with };
        match Toolbox::of_files().run(&call, folder) {
            Heard::CameBack { words, failed } => (words, failed),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn read_gives_numbered_lines_or_a_part_of_them() {
        let mut folder = folder();
        assert_eq!(run("read", json!({ "path": "notes.txt" }), &mut folder).0, "   1  one\n   2  two\n   3  three");
        assert_eq!(run("read", json!({ "path": "notes.txt", "from": 2, "lines": "1" }), &mut folder).0, "   2  two");
        assert_eq!(run("read", json!({ "path": "notes.txt", "from": 9 }), &mut folder).0, "notes.txt has 3 lines; none from line 9.");
        // Zero lines asked for is read as one.
        assert_eq!(run("read", json!({ "path": "notes.txt", "lines": 0 }), &mut folder).0, "   1  one");
    }

    #[test]
    fn read_lists_a_folder() {
        let mut folder = folder();
        assert_eq!(run("read", json!({}), &mut folder).0, "notes.txt\nsrc/");
        assert_eq!(run("read", json!({ "path": "src" }), &mut folder).0, "main.rs");
        assert_eq!(run("read", json!({}), &mut MemoryFolder::default()).0, "The folder is empty.");
    }

    #[test]
    fn write_makes_a_file_and_edit_changes_one_place() {
        let mut folder = folder();
        assert_eq!(run("write", json!({ "path": "new/a.txt", "text": "x\ny\n" }), &mut folder), ("Wrote new/a.txt: 2 lines.".into(), false));
        assert_eq!(run("edit", json!({ "path": "notes.txt", "old": "two", "new": "2" }), &mut folder), ("Edited notes.txt.".into(), false));
        assert_eq!(folder.read("notes.txt").unwrap(), "one\n2\nthree\n");
    }

    #[test]
    fn edit_says_why_it_changed_nothing() {
        let mut folder = folder();
        folder.write("twice.txt", "a a").unwrap();
        let (missing, failed) = run("edit", json!({ "path": "notes.txt", "old": "four", "new": "4" }), &mut folder);
        assert!(failed);
        assert!(missing.contains("is not in notes.txt"), "{missing}");
        assert!(run("edit", json!({ "path": "twice.txt", "old": "a", "new": "b" }), &mut folder).0.contains("2 times"));
        assert!(run("edit", json!({ "path": "notes.txt", "old": "", "new": "b" }), &mut folder).0.contains("`old` is empty"));
        assert_eq!(folder.read("twice.txt").unwrap(), "a a");
    }

    #[test]
    fn a_path_that_leads_out_of_the_folder_is_refused() {
        let mut folder = folder();
        for path in ["/etc/passwd", "../secret", "src/../../secret", "C:\\secret", "\\secret"] {
            let (words, failed) = run("read", json!({ "path": path }), &mut folder);
            assert!(failed, "{path}: {words}");
            assert!(run("write", json!({ "path": path, "text": "x" }), &mut folder).1, "{path}");
        }
        assert_eq!(path_parts("./src//main.rs").unwrap(), ["src", "main.rs"]);
    }

    #[test]
    fn a_drive_is_refused_but_a_colon_inside_a_name_is_not() {
        for path in ["C:", "C:\\notes.txt", "d:/notes.txt"] {
            assert!(path_parts(path).is_err(), "{path}");
        }
        let mut folder = folder();
        assert_eq!(run("write", json!({ "path": "a:b.txt", "text": "x\n" }), &mut folder), ("Wrote a:b.txt: 1 lines.".into(), false));
        assert_eq!(run("read", json!({ "path": "a:b.txt" }), &mut folder).0, "   1  x");
        assert_eq!(path_parts("notes/10:30.txt").unwrap(), ["notes", "10:30.txt"]);
    }

    #[test]
    fn a_missing_file_and_a_missing_tool_are_results_not_crashes() {
        let mut folder = folder();
        assert_eq!(run("read", json!({ "path": "nope.txt" }), &mut folder), ("nope.txt: no such file.".into(), true));
        assert_eq!(run("fly", json!({}), &mut folder), ("This host has no tool named fly.".into(), true));
        assert!(run("write", json!({ "path": "src", "text": "x" }), &mut folder).0.contains("is a folder"));
        let (words, failed) = run("write", json!({ "path": "notes.txt/inner.txt", "text": "x" }), &mut folder);
        assert!(failed);
        assert_eq!(words, "notes.txt is a file, so it cannot hold notes.txt/inner.txt.");
    }

    #[test]
    fn a_long_result_is_cut_and_says_so() {
        let long = "é".repeat(MOST_BACK);
        let shown = cut_to_most(long.clone());
        assert!(shown.len() < long.len(), "{}", shown.len());
        assert!(shown.contains("[cut here:"));
        assert_eq!(cut_to_most("short".to_string()), "short");
    }
}
