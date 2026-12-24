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
use engine::{ArtifactSpec, Error, Markdown, Memory, Phase, Skill, Store};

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
    Phase(String, bool),
    /// After this phase it waits for the person's word.
    Ask(String, bool),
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
    let switch = |key: &str, one: &str, on: bool, rank: fn(&str) -> usize| line(key, &switched(named(files, name, key)?, one, on, rank));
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
        Change::Tool(tool, on) => switch("tools", tool, *on, |_| 0),
        Change::Skill(skill, on) => switch("skills", skill, *on, |_| 0),
        Change::Always(skill, on) => switch("always", skill, *on, |_| 0),
        Change::Artifact(artifact, on) => switch("artifacts", artifact, *on, |_| 0),
        Change::Ask(phase, on) => switch("ask", phase, *on, rank),
        Change::Retries(number) => line("retries", number),
        // One it no longer has cannot be waited after: the agent would not start.
        Change::Phase(phase, false) if named(files, name, "ask")?.contains(phase) => {
            make(files, name, &Change::Ask(phase.clone(), false))?;
            make(files, name, change)
        }
        Change::Phase(phase, on) => switch("phases", phase, *on, rank),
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

pub fn phase_names(phases: &[Phase]) -> Vec<String> {
    phases.iter().map(|phase| phase.name.clone()).collect()
}

/// A line's names, `a, b`, with `name` in it or out of it. Those already there keep their order.
fn switched(mut names: Vec<String>, name: &str, on: bool, rank: fn(&str) -> usize) -> String {
    names.retain(|known| on || known != name);
    if on && !names.iter().any(|known| known == name) {
        put_in(&mut names, name, rank);
    }
    names.join(", ")
}

/// A new name goes before the first that comes after it by rank; else at the end.
fn put_in(names: &mut Vec<String>, name: &str, rank: fn(&str) -> usize) {
    let place = names.iter().position(|known| rank(known) > rank(name)).unwrap_or(names.len());
    names.insert(place, name.to_string());
}

/// Where a phase stands among the others when nobody has said: from the design to the review, then the rest.
fn rank(phase: &str) -> usize {
    const FIRST: [&str; 6] = ["design", "skeleton", "work", "build", "check", "review"];
    FIRST.iter().position(|first| *first == phase).unwrap_or(FIRST.len())
}

/// Every phase there is, those of the agent in its own order, and each other one where it would go:
/// so a phase turned off and on again stays where it was on the page.
pub fn phases_in_order(set: &[String], every: &[String]) -> Vec<String> {
    let mut names = set.to_vec();
    let mut others: Vec<&String> = every.iter().filter(|name| !set.contains(name)).collect();
    others.sort_by_key(|name| rank(name));
    for name in others {
        put_in(&mut names, name, rank);
    }
    names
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
        duplicate(&files, "builder", "ada").unwrap();
        let changes = [
            (Change::Description("Writes programs.".into()), "description: Writes programs."),
            (Change::Model(Some("Small-4bit".into())), "model: Small-4bit"),
            (Change::Reasoning(Some("high".into())), "reasoning: high"),
            (Change::Memory(false), "memory: off"),
            (Change::Folder("dev/other".into()), "folder: dev/other"),
            (Change::Place(Some("computer".into())), "place: computer"),
            (Change::Tool("files".into(), true), "tools: canvas, files"),
            (Change::Tool("theme".into(), true), "tools: canvas, files, theme"),
            (Change::Tool("files".into(), false), "tools: canvas, theme"),
            (Change::Skill("brief".into(), true), "skills: strategies, change-code, show-design, brief"),
            (Change::Always("strategies".into(), true), "always: developer, strategies"),
            (Change::Artifact("team".into(), true), "artifacts: workspace, team"),
            (Change::Artifact("workspace".into(), false), "artifacts: team"),
            (Change::Ask("skeleton".into(), true), "ask: skeleton"),
            (Change::Ask("design".into(), true), "ask: design, skeleton"),
            (Change::Retries("4".into()), "retries: 4"),
            (Change::Phase("skeleton".into(), false), "phases: design, build, check, review"),
            (Change::Phase("skeleton".into(), true), "phases: design, skeleton, build, check, review"),
            (Change::Instructions("Be exact.".into()), "Be exact."),
        ];
        for (change, line) in &changes {
            make(&files, "ada", change).unwrap();
            let text = written.read("agents/ada/agent.md").unwrap().unwrap();
            assert!(text.lines().any(|written| written == *line), "{change:?}:\n{text}");
        }
        let ada = agent(&files, "ada").unwrap();
        assert_eq!((ada.instructions.as_str(), ada.memory, ada.retries), ("Be exact.", false, 4));
        assert_eq!(ada.ask, ["design"], "a phase turned off is waited after no more");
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
    fn the_phases_keep_the_order_of_their_line_and_a_new_one_goes_where_it_belongs() {
        let names = |words: &str| words.split(", ").map(str::to_string).collect::<Vec<String>>();
        let on = |set: &str, name: &str| switched(names(set), name, true, rank);
        assert_eq!(on("check, build", "review"), "check, build, review", "an order the person wrote stays");
        assert_eq!(on("build, review", "check"), "build, check, review");
        assert_eq!(on("build", "build"), "build");
        assert_eq!(phases_in_order(&names("check, build"), &names("build, check, design, review")), ["design", "check", "build", "review"]);
        assert_eq!(phases_in_order(&[], &names("build, check, design")), ["design", "build", "check"]);
    }

    #[test]
    fn a_shipped_agent_is_told_from_one_a_person_made() {
        assert!(ships("chat") && ships("builder") && !ships("ada"));
    }

    #[test]
    fn a_name_that_is_gone_stays_in_its_line_until_it_is_turned_off() {
        let files = files();
        chat::agents::make(&files, "ada", "", "").unwrap();
        let written = files.record(EngineSpec::KIND, "ada").unwrap().unwrap().with("skills", "brief, lost");
        files.write(EngineSpec::KIND, "ada", &written.values()).unwrap();
        make(&files, "ada", &Change::Skill("bun-app".into(), true)).unwrap();
        assert_eq!(named(&files, "ada", "skills").unwrap(), ["brief", "lost", "bun-app"]);
        make(&files, "ada", &Change::Skill("lost".into(), false)).unwrap();
        assert_eq!(named(&files, "ada", "skills").unwrap(), ["brief", "bun-app"]);
    }
}
