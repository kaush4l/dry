//! change.rs: what a person may change of an agent on its page, each a value of its own, and how it
//! is written: one line of `agent.md`, its instructions, or one of its two notes.
//!
//! ```text
//! Phase("design", on) ──► agent.md: `phases: build, check` ──► `phases: design, build, check`
//! ```

use std::sync::Arc;

use chat::Note;
use chat::agents::{named, set, set_instructions, set_note};
use engine::store::cleaned_text;
use engine::{ArtifactSpec, Error, Markdown, Memory, Skill, Store};

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Description(String),
    Instructions(String),
    /// None: the app's own, from the settings.
    Model(Option<String>),
    Reasoning(Option<String>),
    Memory(bool),
    Note(Note, String),
    /// A note as its box holds it, and as the box had it when it was last written: what the agent
    /// noted or forgot meanwhile, the box does not show, and it stays done.
    NoteTyped { note: Note, before: String, typed: String },
    Skill(String, bool),
    /// A skill that is in every prompt.
    Always(String, bool),
    /// An artifact made from a file, with all it holds.
    Artifact(String, bool),
    Tool(String, bool),
    /// The lines of when work went in phases are taken out. (That it need not wait after one is the person's to say.)
    NoPhases,
    /// How often an answer that cannot be read is sent back. Empty: once.
    Retries(String),
    /// Empty: `dev/{name}`.
    Folder(String),
    /// `sandbox` or `computer`. None: the one in the settings.
    Place(Option<String>),
}

/// Write the change to the agent `name`. One its file cannot take is refused, and the file stays.
pub fn make(files: &Arc<dyn Store>, name: &str, change: &Change) -> Result<(), Error> {
    let line = |key: &str, value: &str| set(files, name, key, value);
    let switch = |key: &str, one: &str, on: bool| line(key, &switched(named(files, name, key)?, one, on));
    match change {
        Change::Description(words) => line("description", words),
        Change::Instructions(words) => set_instructions(files, name, words),
        Change::Model(model) => line("model", model.as_deref().unwrap_or_default()),
        Change::Reasoning(level) => line("reasoning", level.as_deref().unwrap_or_default()),
        Change::Memory(on) => line("memory", if *on { "on" } else { "off" }),
        Change::Note(note, text) => set_note(files, name, *note, text),
        Change::NoteTyped { note, before, typed } => set_note(files, name, *note, &joined(before, &files.note(name, *note)?, typed)),
        Change::Folder(path) => line("folder", path),
        Change::Place(place) => line("place", place.as_deref().unwrap_or_default()),
        Change::Tool(tool, on) => switch("tools", tool, *on),
        Change::Skill(skill, on) => switch("skills", skill, *on),
        Change::Always(skill, on) => switch("always", skill, *on),
        Change::Artifact(artifact, on) => switch("artifacts", artifact, *on),
        Change::Retries(number) => line("retries", number),
        Change::NoPhases => line("ask", "").and_then(|()| line("phases", "")),
    }
}

/// What was typed over `before`, with what became of the note itself since: the lines it has more, and
/// without those it has no more. A note is a line for each thing, so lines are what is compared.
fn joined(before: &str, now: &str, typed: &str) -> String {
    let (before, typed) = (cleaned_text(before), cleaned_text(typed));
    let has = |text: &str, line: &str| text.lines().any(|known| known == line);
    let stays = typed.lines().filter(|line| line.trim().is_empty() || !has(&before, line) || has(now, line));
    let more = now.lines().filter(|line| !line.trim().is_empty() && !has(&before, line) && !has(&typed, line));
    stays.chain(more).collect::<Vec<_>>().join("\n")
}

pub fn skill_names(skills: &[Skill]) -> Vec<String> {
    skills.iter().map(|skill| skill.name.clone()).collect()
}

pub fn artifact_names(artifacts: &[ArtifactSpec]) -> Vec<String> {
    artifacts.iter().map(|artifact| artifact.name.clone()).collect()
}

/// A line's names, `a, b`, with `name` in it or out of it. Those already there keep their order.
fn switched(mut names: Vec<String>, name: &str, on: bool) -> String {
    names.retain(|known| on || known != name);
    if on && !names.iter().any(|known| known == name) {
        names.push(name.to_string());
    }
    names.join(", ")
}

/// Whether an agent ships with the app: deleted, it is there again.
pub fn ships(name: &str) -> bool {
    let shipped = chat::over_shipped(Arc::new(Markdown::new(Arc::new(Memory::default()))));
    chat::agents(&shipped).iter().any(|agent| agent == name)
}

#[cfg(test)]
mod tests {
    use chat::agents::{agent, named};
    use engine::{EngineSpec, Record};

    use super::*;
    use chat::agents::{duplicate, note};

    /// The files written, and the agents over them.
    fn written() -> (Arc<dyn engine::Files>, Arc<dyn Store>) {
        let files: Arc<dyn engine::Files> = Arc::new(Memory::default());
        (files.clone(), chat::over_shipped(Arc::new(Markdown::new(files))))
    }

    fn files() -> Arc<dyn Store> {
        written().1
    }

    /// Every row of the page writes its line, and only its line.
    #[test]
    fn every_change_reaches_the_agents_file() {
        let (written, files) = written();
        chat::agents::set(&files, "builder", "phases", "design, build").unwrap();
        chat::agents::set(&files, "builder", "ask", "design").unwrap();
        duplicate(&files, "builder", "ada").unwrap();
        let changes = [
            (Change::Description("Writes programs.".into()), "description: Writes programs."),
            (Change::Model(Some("Small-4bit".into())), "model: Small-4bit"),
            (Change::Reasoning(Some("high".into())), "reasoning: high"),
            (Change::Memory(false), "memory: off"),
            (Change::Folder("dev/other".into()), "folder: dev/other"),
            (Change::Place(Some("computer".into())), "place: computer"),
            (Change::Tool("files".into(), true), "tools: by skill, files"),
            (Change::Tool("theme".into(), true), "tools: by skill, files, theme"),
            (Change::Tool("files".into(), false), "tools: by skill, theme"),
            (Change::Skill("web-app".into(), false), "skills: files, python-app, bun-app, change-code, write-code, design, look-back"),
            (Change::Always("write-code".into(), true), "always: write-code"),
            (Change::Artifact("workspace".into(), true), "artifacts: workspace"),
            (Change::Retries("4".into()), "retries: 4"),
            (Change::Instructions("Be exact.".into()), "Be exact."),
        ];
        for (change, line) in &changes {
            make(&files, "ada", change).unwrap();
            let text = written.read("agents/ada/agent.md").unwrap().unwrap();
            assert!(text.lines().any(|written| written == *line), "{change:?}:\n{text}");
        }
        let ada = agent(&files, "ada").unwrap();
        assert_eq!((ada.instructions.as_str(), ada.memory, ada.retries), ("Be exact.", false, 4));
        assert_eq!((ada.phases.len(), ada.ask.len()), (2, 1));
        make(&files, "ada", &Change::NoPhases).unwrap();
        let ada = agent(&files, "ada").unwrap();
        assert_eq!((ada.phases.len(), ada.ask.len()), (0, 0));
        assert!(make(&files, "ada", &Change::Retries("often".into())).is_err());
    }

    #[test]
    fn back_to_the_apps_own_takes_the_line_out() {
        let files = files();
        for change in [Change::Model(Some("Small".into())), Change::Reasoning(Some("high".into())), Change::Folder("dev/x".into()), Change::Place(Some("computer".into()))] {
            make(&files, "chat", &change).unwrap();
        }
        for change in [Change::Model(None), Change::Reasoning(None), Change::Folder(String::new()), Change::Place(None)] {
            make(&files, "chat", &change).unwrap();
        }
        let chat = agent(&files, "chat").unwrap();
        assert_eq!((chat.model, chat.reasoning, chat.folder, chat.place), (None, None, None, None));
    }

    #[test]
    fn a_note_is_kept_and_cleared_and_a_refused_change_leaves_the_file() {
        let (written, files) = written();
        make(&files, "chat", &Change::Note(Note::Person, "Likes tea.".into())).unwrap();
        assert_eq!(note(&files, "chat", Note::Person), "Likes tea.");
        make(&files, "chat", &Change::Note(Note::Person, String::new())).unwrap();
        assert_eq!(note(&files, "chat", Note::Person), "");
        let before = written.read("agents/chat/agent.md");
        assert!(make(&files, "chat", &Change::Skill("no-such-skill".into(), true)).is_err());
        assert_eq!(written.read("agents/chat/agent.md"), before);
    }

    #[test]
    fn what_an_agent_noted_while_its_box_was_open_stays_when_the_person_types_there() {
        let files = files();
        let set = |text: &str| make(&files, "chat", &Change::Note(Note::Work, text.into())).unwrap();
        let typed = |before: &str, typed: &str| {
            make(&files, "chat", &Change::NoteTyped { note: Note::Work, before: before.into(), typed: typed.into() }).unwrap();
            note(&files, "chat", Note::Work)
        };
        set("- port 8080\n- tests pass");
        let opened = note(&files, "chat", Note::Work);
        set("- port 8080\n- uses Bun"); // it forgot one line and noted another
        let first = format!("{opened}\n- likes t");
        assert_eq!(typed(&opened, &first), "- port 8080\n- likes t\n- uses Bun");
        let second = format!("{opened}\n- likes tea ");
        assert_eq!(typed(&first, &second), "- port 8080\n- likes tea\n- uses Bun", "and at each pause after");
        assert_eq!(typed(&second, "- likes tea"), "- likes tea\n- uses Bun", "a line the person takes out is out");
        assert_eq!(typed("- likes tea", ""), "- uses Bun");
    }

    #[test]
    fn a_shipped_agent_is_told_from_one_a_person_made() {
        assert!(ships("chat") && ships("builder") && !ships("ada"));
    }

    #[test]
    fn a_name_that_is_gone_stays_in_its_line_until_it_is_turned_off() {
        let files = files();
        chat::agents::make(&files, "ada", "", "").unwrap();
        let written = files.record(EngineSpec::KIND, "ada").unwrap().unwrap().with("skills", "design, lost");
        files.write(EngineSpec::KIND, "ada", &written.values()).unwrap();
        make(&files, "ada", &Change::Skill("bun-app".into(), true)).unwrap();
        assert_eq!(named(&files, "ada", "skills").unwrap(), ["design", "lost", "bun-app"]);
        make(&files, "ada", &Change::Skill("lost".into(), false)).unwrap();
        assert_eq!(named(&files, "ada", "skills").unwrap(), ["design", "bun-app"]);
    }
}
