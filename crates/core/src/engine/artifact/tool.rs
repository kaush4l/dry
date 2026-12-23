//! The `artifact` tool: makes, replaces or removes one artifact.
//!
//! ```text
//!   { "name": "plan", "text": "1. read\n2. answer" } ──► artifacts/plan.md is written
//!   { "name": "plan", "text": "" }                    ──► artifacts/plan.md is emptied: no artifact
//! ```
//!
//! It works on any `Folder`, so it is the same tool in every mode. It only
//! checks and writes; what the model is then shown of an artifact is made
//! elsewhere, at each ask (`gather`).
//!
//! A text is checked before it is written, so a mistake is told to the
//! model now and not found at the next ask: the name, the kind a first
//! line `kind:` names, and the lines a kind keeps under it.
//!
//! A `Folder` cannot remove a file, so removing writes the file empty, and
//! an empty file is no artifact.

use super::super::card::Card;
use super::super::declaration::ARTIFACT;
use super::super::tool::{Folder, Tool, path_parts};
use super::{Kind, Written, file_of, kinds, paths_of, written};
use crate::machine::Mode;
use crate::ui::outline::is_name;
use serde_json::Value;

/// Makes, replaces or removes an artifact.
pub struct ArtifactTool;

impl Tool for ArtifactTool {
    fn name(&self) -> &'static str {
        ARTIFACT.name
    }

    fn card(&self) -> Card {
        // (Its card is the same in every mode; any mode will do.)
        ARTIFACT.card(Mode::Native)
    }

    fn run(&self, with: &Value, folder: &mut dyn Folder) -> Result<String, String> {
        let name = with["name"].as_str().unwrap_or_default().trim();
        let text = with["text"].as_str().unwrap_or_default();
        if !is_name(name) {
            return Err(format!("artifact: `{name}` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do."));
        }
        let file = file_of(name);
        if text.trim().is_empty() {
            // (`is_ok_and`: the file could be read, and something is in it.)
            if !folder.read(&file).is_ok_and(|old| !old.trim().is_empty()) {
                return Err(format!("artifact: there is no artifact named {name} to remove. To make one, give its text."));
            }
            folder.write(&file, "")?;
            return Ok(format!("Removed the artifact {name}."));
        }
        let kind = checked(text)?;
        folder.write(&file, text)?;
        Ok(match kind {
            Some(kind) => format!("Saved the artifact {name}. It shows {}.", kind.about()),
            // (Counted as it is shown: without the line breaks at its end.)
            None => format!("Saved the artifact {name} ({} characters).", text.trim_end().chars().count()),
        })
    }
}

/// The kind a text makes its artifact (`None`: a plain one), or what is
/// wrong with the text, said so the model can put it right.
fn checked(text: &str) -> Result<Option<Kind>, String> {
    let (kind, under) = match written(text) {
        Written::Plain => return Ok(None),
        Written::Unknown(word) => {
            return Err(format!("artifact: `{word}` is not a kind of artifact. The kinds are: {}. For a plain text, leave the `kind:` line out.", kinds()));
        }
        Written::Live(kind, under) => (kind, under),
    };
    if kind != Kind::File {
        // These kinds keep nothing: all they show comes from outside.
        if !under.trim().is_empty() {
            return Err(format!("artifact: a {word} artifact is only the line `kind: {word}`; what it shows is made anew each time.", word = kind.word()));
        }
        return Ok(Some(kind));
    }
    let paths = paths_of(under).map_err(|line| format!("artifact: `{line}` is not `path: <file>`. A file artifact is `kind: file`, then a line `path: <file>` for each file."))?;
    if paths.is_empty() {
        return Err("artifact: a file artifact names its files: after `kind: file`, a line `path: <file>` for each.".to_string());
    }
    for path in paths {
        // The same rule every folder checks its paths with.
        if path_parts(path)?.is_empty() {
            return Err("artifact: `path:` is empty; give the file, such as src/main.rs.".to_string());
        }
    }
    Ok(Some(kind))
}

#[cfg(test)]
mod tests {
    use super::super::super::run::{Call, Heard};
    use super::super::super::tool::{MemoryFolder, Toolbox};
    use super::*;
    use serde_json::json;

    /// Call the tool: what the model is told, and whether it failed.
    fn run(name: &str, text: &str, folder: &mut MemoryFolder) -> (String, bool) {
        let call = Call { id: "1".into(), name: "artifact".into(), with: json!({ "name": name, "text": text }) };
        match Toolbox::default().with(ArtifactTool).run(&call, folder) {
            Heard::CameBack { words, failed } => (words, failed),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_tool_makes_replaces_and_removes_an_artifact() {
        let mut folder = MemoryFolder::default();
        assert_eq!(run("plan", "1. read\n2. answer", &mut folder), ("Saved the artifact plan (17 characters).".into(), false));
        assert_eq!(folder.read("artifacts/plan.md").unwrap(), "1. read\n2. answer");
        assert_eq!(run("plan", "1. read", &mut folder), ("Saved the artifact plan (7 characters).".into(), false));
        assert_eq!(folder.read("artifacts/plan.md").unwrap(), "1. read");
        // Removed: the file is emptied, and an empty file is no artifact.
        assert_eq!(run("plan", "", &mut folder), ("Removed the artifact plan.".into(), false));
        assert_eq!(folder.read("artifacts/plan.md").unwrap(), "");
        assert!(super::super::gather(&folder, &Default::default()).artifacts.is_empty());
        let (again, failed) = run("plan", " \n", &mut folder);
        assert_eq!((again.as_str(), failed), ("artifact: there is no artifact named plan to remove. To make one, give its text.", true));
    }

    #[test]
    fn a_bad_name_is_told_to_the_model_and_nothing_is_written() {
        let mut folder = MemoryFolder::default();
        for name in ["", "My Plan", "../run", "plan.md", "a/b", "9lives"] {
            let (words, failed) = run(name, "x", &mut folder);
            assert!(failed && words.contains("cannot be an artifact's name. A name is lower-case letters, digits and dashes"), "{name}: {words}");
        }
        assert!(folder.files.is_empty());
        // Spaces around a good name are not part of it.
        assert!(!run(" to-do ", "x", &mut folder).1);
        assert!(folder.is_there("artifacts/to-do.md"));
    }

    #[test]
    fn an_unknown_kind_is_told_to_the_model_with_the_kinds_there_are() {
        let mut folder = MemoryFolder::default();
        let (words, failed) = run("sky", "kind: weather", &mut folder);
        assert!(failed);
        assert_eq!(words, "artifact: `weather` is not a kind of artifact. The kinds are: clock, file, terminal, sessions. For a plain text, leave the `kind:` line out.");
        assert!(folder.files.is_empty());
    }

    #[test]
    fn a_kind_is_saved_when_the_lines_under_it_are_its_own() {
        let mut folder = MemoryFolder::default();
        assert_eq!(run("now", "kind: clock\n", &mut folder), ("Saved the artifact now. It shows the date and time now.".into(), false));
        assert_eq!(run("code", "kind: file\npath: src/main.rs\n\npath: notes.txt\n", &mut folder), ("Saved the artifact code. It shows these files as they are now.".into(), false));
        let wrong = [
            ("kind: clock\nAsia/Kolkata", "a clock artifact is only the line `kind: clock`"),
            ("kind: file", "a file artifact names its files"),
            ("kind: file\nsrc/main.rs", "`src/main.rs` is not `path: <file>`"),
            ("kind: file\npath: ../secret", "`..` leads out of the folder"),
            ("kind: file\npath:", "`path:` is empty"),
        ];
        for (text, why) in wrong {
            let (words, failed) = run("odd", text, &mut folder);
            assert!(failed && words.contains(why), "{text}: {words}");
        }
        assert!(!folder.is_there("artifacts/odd.md"));
    }
}
