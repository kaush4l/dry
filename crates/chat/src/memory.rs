//! memory.rs: what an agent remembers from one chat to the next, for `memory: on`. Two files in its
//! folder, `memory/MEMORY.md` (its notes) and `memory/USER.md` (the person), a line for each thing.
//! All of both is in every prompt, so each is kept short. A cleared chat leaves them as they are.

use std::sync::Arc;

use engine::Store;
use engine::tool::{Artifact, Live, Part, Tool, at_once};

use crate::agents::{Note, set_note};
use crate::desk::parts;

/// The most characters each of the two holds.
const MOST: usize = 4_000;

/// The artifact `memory` of one agent.
pub fn artifact(files: &Arc<dyn Store>, agent: &str) -> Artifact {
    let tool = |name: &str, description: &str, change: fn(&str, &str) -> Result<String, String>| {
        let (files, agent) = (files.clone(), agent.to_string());
        let call = at_once(move |input| {
            let [about, text] = parts(input, "add(notes, the tests are run with sh test.sh)")?;
            let about = about_of(&about.text)?;
            let before = files.note(&agent, about).map_err(|problem| problem.to_string())?;
            let after = change(&before, &text.lines())?;
            set_note(&files, &agent, about, &after).map_err(|problem| problem.to_string())?;
            Ok(format!("kept; {} of {MOST} characters used", after.chars().count()))
        });
        Part::Tool(Tool::new(name, description, &["about: notes | person", "text"], call))
    };
    let parts = vec![
        tool("add", "Remembers one thing in a short sentence, about `notes` or `person`: memory.add(person, prefers short answers).", added),
        tool("remove", "Forgets the line that holds these words: memory.remove(notes, sh test.sh). To change a line, remove it and add the new one.", removed),
    ];
    let (files, agent) = (files.clone(), agent.to_string());
    // One that cannot be read says why, not that there is nothing yet.
    let context = Remembered { files, agent };
    let description = "What you remember from one chat to the next. Keep what will still be true and useful then: in `notes`, what you learned about the work and where things are; in `person`, what they like and how they want things done. Not what is said or being done now.";
    Artifact { name: "memory".into(), description: description.into(), parts, context: Some(Arc::new(context)) }
}

/// The two notes of one agent, as they are now.
struct Remembered {
    files: Arc<dyn Store>,
    agent: String,
}

impl Remembered {
    fn read(&self) -> [String; 2] {
        [Note::Work, Note::Person].map(|note| self.files.note(&self.agent, note).unwrap_or_else(|problem| problem.to_string()))
    }
}

impl Live for Remembered {
    fn context(&self) -> String {
        let [work, person] = self.read();
        shown(&work, &person)
    }

    /// What it remembers is for every chat, whether its tools are open or not.
    fn stands(&self) -> bool {
        self.read().iter().any(|note| !note.trim().is_empty())
    }
}

fn about_of(word: &str) -> Result<Note, String> {
    match word.trim().to_lowercase().as_str() {
        "notes" => Ok(Note::Work),
        "person" => Ok(Note::Person),
        other => Err(format!("{other}: it is about `notes` or `person`: add(notes, …)")),
    }
}

fn added(before: &str, text: &str) -> Result<String, String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = format!("- {}", text.trim_start_matches("- "));
    if text.is_empty() {
        return Err("give what is to be remembered".to_string());
    }
    if before.lines().any(|known| known == line) {
        return Ok(before.to_string());
    }
    let after = format!("{}\n{line}", before.trim_end()).trim_start().to_string();
    match after.chars().count() {
        length if length > MOST => Err(format!("that would be {length} characters, and it holds {MOST}: first remove what is no longer needed")),
        _ => Ok(after),
    }
}

fn removed(before: &str, text: &str) -> Result<String, String> {
    let words = text.trim().trim_start_matches("- ");
    let holding: Vec<&str> = before.lines().filter(|line| !words.is_empty() && line.contains(words)).collect();
    match holding.as_slice() {
        [] => Err(format!("no line holds {words:?}")),
        [held] => Ok(before.lines().filter(|line| line != held).collect::<Vec<_>>().join("\n")),
        several => Err(format!("{} lines hold that: give more of the one you mean:\n{}", several.len(), several.join("\n"))),
    }
}

fn shown(notes: &str, person: &str) -> String {
    let or_nothing = |text: &str| if text.trim().is_empty() { "(nothing yet)".to_string() } else { text.trim().to_string() };
    format!("Your notes:\n{}\nThe person:\n{}", or_nothing(notes), or_nothing(person))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_is_remembered_once_and_forgotten_by_words_of_its_line() {
        let one = added("", "Likes tea,\nnot coffee").unwrap();
        assert_eq!(one, "- Likes tea, not coffee");
        assert_eq!(added(&one, "- Likes tea, not coffee").unwrap(), one);
        let two = added(&one, "Likes trains").unwrap();
        assert!(removed(&two, "Likes").unwrap_err().contains("2 lines hold that"));
        assert!(removed(&two, "boats").is_err() && removed(&two, " ").is_err());
        assert_eq!(removed(&two, "tea").unwrap(), "- Likes trains");
    }

    #[test]
    fn a_full_memory_asks_for_room_before_it_takes_more() {
        let full = added("", &"x".repeat(MOST - 2)).unwrap();
        assert!(added(&full, "y").unwrap_err().contains("first remove"));
    }

    #[test]
    fn notes_that_cannot_be_read_are_not_written_over_and_the_agent_is_told() {
        let scratch = crate::tests::Scratch::new("latin");
        let path = scratch.0.join("agents/ada/memory/MEMORY.md");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"- Likes caf\xe9s\n").unwrap();
        let store = crate::kept(&scratch.0);
        let memory = artifact(&store, "ada");
        let Part::Tool(add) = &memory.parts[0] else { panic!("add is a tool") };
        let said = pollster::block_on((add.call)("notes, the port is 8080"));
        assert!(said.unwrap_err().contains("not UTF-8"));
        assert_eq!(std::fs::read(&path).unwrap(), b"- Likes caf\xe9s\n");
        assert!(memory.context.unwrap().context().contains("not UTF-8"), "it does not read as nothing yet");
    }
}
