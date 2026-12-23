//! agents.rs: the Agents page's one element (`ui/elements/agents.md`): the agents there are, and the
//! open one's overview, every row of which can be changed where it stands.
//!
//! ```text
//! agents.rs           what the page holds, and what is done with it
//! agents/change.rs    each change, and how it reaches agents/{name}/agent.md
//! agents/draw.rs      the list, the overview and its rows
//! a row pressed ──► its editor ──► Change ──► chat::agents ──► the files ──► read again
//! ```
//!
//! What is typed is written once typing pauses, and at once when the box is left; everything else at
//! the press. The files are the chat page's too, and each reads them again when the other changed
//! them (`chat/ink.rs`, `Changed`). Nothing here starts an agent or its Linux machine.

mod change;
mod draw;

use std::sync::{Arc, Mutex};

use chat::agents::{FIRST, with_team};
use chat::{Desk, Note, Settings, Themes};
use dry_core::ui::{Word, measure, word};
use engine::tool::{Artifact, Part, Tool, Toolbox};
use engine::{ArtifactSpec, EngineSpec, Phase, Skill, Store};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Subscription, Window, div};
use gpui_component::input::{InputEvent, InputState, TextareaState};

use crate::chat::PAUSE;
use crate::chat::ink::{self, Changed, ChatWith, Working, language, work};
use crate::components::Typed;
use crate::elements::measured_px;
use crate::view;
use change::Change;

/// The page this element is on.
const PAGE: &str = "agents";

/// The Agents page's element, kept by the page under its id.
pub fn draw(id: &str, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let page: Entity<Page> = kept.get_or_make(id, || cx.new(|cx| Page::new(ink::files(), window, cx)));
    // Laid over the box the column stretches, as the chat is: the overview scrolls inside it.
    div().relative().w_full().min_h(measured_px(measure::AGENTS_LEAST_HEIGHT, cx)).child(div().absolute().inset_0().flex().flex_col().child(page)).into_any_element()
}

/// A row that opens in place.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Row {
    Description,
    Instructions,
    Model,
    Reasoning,
    Memory,
    Note(Note),
    Skills,
    Always,
    Tools,
    Artifacts,
    Phases,
    Retries,
    Folder,
    /// The row at the foot, where a duplicate is named and a deletion asked about.
    Foot,
}

/// What the person is asked before it is done.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Asking {
    New,
    Duplicate,
    Delete,
}

/// The box a row's words are typed in.
enum Words {
    Line(Entity<InputState>),
    Lines(Entity<TextareaState>),
}

struct Editor {
    words: Words,
    /// The words as the file has them.
    written: String,
    _heard: Subscription,
}

impl Editor {
    fn value(&self, cx: &App) -> String {
        match &self.words {
            Words::Line(line) => line.read(cx).value().to_string(),
            Words::Lines(lines) => lines.read(cx).value().to_string(),
        }
    }
}

/// An agent in the list: its name, and what it is for or why it cannot be read.
struct Listed {
    name: String,
    about: Result<String, String>,
}

/// The open agent, with everything its rows say.
struct Shown {
    agent: EngineSpec,
    /// What it noted, and what it knows of the person.
    notes: [String; 2],
}

struct Page {
    files: Arc<dyn Store>,
    /// The tools an agent may be given, as the chat page has them. No app answers these: they are
    /// only read.
    toolbox: Toolbox,
    listed: Vec<Listed>,
    open: String,
    /// The open agent, or why its file cannot be read.
    shown: Result<Shown, String>,
    skills: Vec<Skill>,
    artifacts: Vec<ArtifactSpec>,
    phases: Vec<Phase>,
    settings: Settings,
    models: Vec<String>,
    reached: Option<bool>,
    /// The row that is open, and the box in it when it is typed in.
    row: Option<Row>,
    editor: Option<Editor>,
    /// The row whose change was kept last, and the one that was refused, with why.
    kept: Option<Row>,
    refused: Option<(Row, String)>,
    asking: Option<Asking>,
    new_name: Entity<InputState>,
    new_about: Entity<InputState>,
    /// Each keystroke's number: words are written only for the last one, once typing pauses.
    typed: usize,
    /// Too narrow for the list and the overview side by side.
    narrow: bool,
    is_shown: bool,
}

impl Page {
    fn new(files: Arc<dyn Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = |hint: Word, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(language(cx).say(hint)));
            cx.subscribe(&input, |page: &mut Page, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    page.do_asked(cx);
                }
            })
            .detach();
            input
        };
        cx.observe_global::<Working>(|_, cx| cx.notify()).detach();
        cx.observe_global::<Changed>(|page, cx| page.read_again(cx)).detach();
        cx.observe_global::<view::CurrentSource>(|page, cx| {
            let is_shown = is_on_its_page(cx);
            match (std::mem::replace(&mut page.is_shown, is_shown), is_shown) {
                // Left: what was typed is written, and what was asked is not answered later, when the
                // agent may be at work.
                (true, false) => {
                    page.close_row(cx);
                    (page.asking, page.refused) = (None, None);
                }
                // Shown again: its files may have been changed meanwhile, here or by hand.
                (false, true) => {
                    page.read_again(cx);
                    page.look_for_models(cx);
                }
                _ => {}
            }
        })
        .detach();
        let mut page = Page {
            toolbox: toolbox(),
            listed: Vec::new(),
            open: cx.try_global::<ChatWith>().map_or(FIRST.to_string(), |asked| asked.0.clone()),
            shown: Err(String::new()),
            skills: Vec::new(),
            artifacts: Vec::new(),
            phases: Vec::new(),
            settings: Settings::default(),
            models: Vec::new(),
            reached: None,
            row: None,
            editor: None,
            kept: None,
            refused: None,
            asking: None,
            new_name: hint(word::AGENTS_NEW_NAME, window, cx),
            new_about: hint(word::AGENTS_NEW_ABOUT, window, cx),
            typed: 0,
            narrow: false,
            is_shown: is_on_its_page(cx),
            files,
        };
        page.read_again(cx);
        page.look_for_models(cx);
        page
    }

    /// Everything shown, as the files have it now. A box that is being typed in stays as it is.
    fn read_again(&mut self, cx: &mut Context<Self>) {
        let about = |name: &String| chat::agents::agent(&self.files, name).map(|agent| agent.description).map_err(|error| error.to_string());
        self.listed = chat::agents(&self.files).into_iter().map(|name| Listed { about: about(&name), name }).collect();
        if !self.listed.iter().any(|listed| listed.name == self.open) {
            self.open = FIRST.to_string();
        }
        let notes = [Note::Work, Note::Person].map(|note| chat::agents::note(&self.files, &self.open, note));
        self.shown = chat::agents::agent(&self.files, &self.open).map(|agent| Shown { agent, notes }).map_err(|error| error.to_string());
        self.settings = crate::chat::connect::settings(&self.files, cx);
        // One of these that cannot be read says so by the rows that list them.
        self.skills = chat::agents::skills(&self.files).unwrap_or_else(|error| self.refuse(Row::Skills, error.to_string()));
        self.artifacts = chat::agents::artifacts(&self.files).unwrap_or_else(|error| self.refuse(Row::Artifacts, error.to_string()));
        self.phases = chat::agents::phases(&self.files).unwrap_or_else(|error| self.refuse(Row::Phases, error.to_string()));
        cx.notify();
    }

    fn refuse<T>(&mut self, row: Row, why: String) -> Vec<T> {
        self.refused = Some((row, why));
        Vec::new()
    }

    fn look_for_models(&mut self, cx: &mut Context<Self>) {
        self.reached = None;
        // Without a model connected there is no server to ask: the chat's first screen says so.
        if !self.settings.is_connected() {
            return;
        }
        let settings = self.settings.clone();
        work(cx, move || async move { chat::models(&settings).await }, |page, listed, _| {
            page.reached = Some(listed.is_ok());
            page.models = listed.unwrap_or_default().into_iter().map(|model| model.name).collect();
        });
    }

    // ── Changing the open agent ──────────────────────────────────────────

    /// Write a change; a refusal is told by its row.
    fn change(&mut self, row: Row, change: Change, cx: &mut Context<Self>) {
        match change::make(&self.files, &self.open, &change) {
            Ok(()) => (self.kept, self.refused) = (Some(row), None),
            Err(error) => (self.kept, self.refused) = (None, Some((row, error.to_string()))),
        }
        self.read_again(cx);
        cx.set_global(Changed);
    }

    /// Open a row in its place, or close it when it is open.
    fn press_row(&mut self, row: Row, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.row == Some(row);
        self.close_row(cx);
        if was_open {
            return;
        }
        self.row = Some(row);
        let Ok(shown) = &self.shown else { return };
        let words = match row {
            Row::Description => shown.agent.description.clone(),
            Row::Instructions => shown.agent.instructions.clone(),
            Row::Note(Note::Work) => shown.notes[0].trim_end().to_string(),
            Row::Note(Note::Person) => shown.notes[1].trim_end().to_string(),
            Row::Folder => folder_of(&shown.agent),
            Row::Retries => shown.agent.retries.to_string(),
            _ => return,
        };
        let is_long = matches!(row, Row::Instructions | Row::Note(_));
        self.editor = Some(if is_long { self.lines(words, window, cx) } else { self.line(words, window, cx) });
    }

    fn line(&mut self, words: String, window: &mut Window, cx: &mut Context<Self>) -> Editor {
        let line = cx.new(|cx| InputState::new(window, cx));
        line.update(cx, |line, cx| {
            // Put in as if typed, so the cursor is after the last word.
            line.insert(words.clone(), window, cx);
            line.focus(window, cx);
        });
        let _heard = cx.subscribe(&line, |page, _, event: &InputEvent, cx| page.heard(event, cx));
        Editor { words: Words::Line(line), written: words, _heard }
    }

    fn lines(&mut self, words: String, window: &mut Window, cx: &mut Context<Self>) -> Editor {
        let lines = cx.new(|cx| TextareaState::new(window, cx).auto_grow(LEAST_LINES, MOST_LINES).default_value(words.clone()));
        lines.update(cx, |lines, cx| lines.focus(window, cx));
        let _heard = cx.subscribe(&lines, |page, _, event: &InputEvent, cx| match event {
            // Enter is a new line there.
            InputEvent::PressEnter { .. } => {}
            event => page.heard(event, cx),
        });
        Editor { words: Words::Lines(lines), written: words, _heard }
    }

    fn heard(&mut self, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => self.once_typed(cx),
            InputEvent::PressEnter { .. } | InputEvent::Blur => self.write_typed(cx),
            InputEvent::Focus => {}
        }
    }

    fn once_typed(&mut self, cx: &mut Context<Self>) {
        self.typed += 1;
        self.kept = None;
        let typed = self.typed;
        cx.spawn(async move |page, cx| {
            cx.background_executor().timer(PAUSE).await;
            // The page is gone only when the window is.
            let _ = page.update(cx, |page, cx| {
                if page.typed == typed {
                    page.write_typed(cx);
                }
            });
        })
        .detach();
    }

    /// Write what the open row's box holds, when that is not what is written.
    fn write_typed(&mut self, cx: &mut Context<Self>) {
        let (Some(row), Some(editor)) = (self.row, &mut self.editor) else { return };
        let value = editor.value(cx);
        if value == editor.written {
            return;
        }
        let before = std::mem::replace(&mut editor.written, value.clone());
        let change = match row {
            Row::Description => Change::Description(value),
            Row::Instructions => Change::Instructions(value),
            Row::Note(note) => Change::NoteTyped { note, before, typed: value },
            Row::Folder => Change::Folder(value),
            Row::Retries => Change::Retries(value),
            _ => return,
        };
        self.change(row, change, cx);
    }

    fn close_row(&mut self, cx: &mut Context<Self>) {
        self.write_typed(cx);
        (self.row, self.editor, self.kept) = (None, None, None);
        cx.notify();
    }

    /// Forget one of the two notes.
    fn clear_note(&mut self, note: Note, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Editor { words: Words::Lines(lines), .. }) = &self.editor {
            lines.update(cx, |lines, cx| lines.set_value("", window, cx));
        }
        if let Some(editor) = &mut self.editor {
            editor.written.clear();
        }
        self.change(Row::Note(note), Change::Note(note, String::new()), cx);
    }

    // ── Which agent, a new one, one less ─────────────────────────────────

    fn open_agent(&mut self, name: String, cx: &mut Context<Self>) {
        self.close_row(cx);
        self.open = name;
        (self.asking, self.refused) = (None, None);
        self.read_again(cx);
    }

    /// Ask, in place, what a new agent or a duplicate is called, or whether to delete this one.
    fn ask(&mut self, asking: Asking, window: &mut Window, cx: &mut Context<Self>) {
        self.close_row(cx);
        self.refused = None;
        self.asking = Some(asking);
        let name = if asking == Asking::Duplicate { free_name(&self.open, &self.listed) } else { String::new() };
        self.new_about.update(cx, |about, cx| about.set_value("", window, cx));
        self.new_name.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            if asking != Asking::Delete {
                input.focus(window, cx);
            }
        });
    }

    /// Do what was asked about.
    fn do_asked(&mut self, cx: &mut Context<Self>) {
        // It may have begun after the question was put: its work would go on with nothing under it.
        if self.asking == Some(Asking::Delete) && self.is_working(cx) {
            return cx.notify();
        }
        let name = self.new_name.read(cx).value().trim().to_string();
        let about = self.new_about.read(cx).value().to_string();
        let (done, then) = match self.asking {
            Some(Asking::New) => (chat::agents::make(&self.files, &name, &about, ""), name),
            Some(Asking::Duplicate) => (chat::agents::duplicate(&self.files, &self.open, &name), name),
            // One that shipped is there again, and stays open.
            Some(Asking::Delete) => (chat::agents::delete(&self.files, &self.open), self.open.clone()),
            None => return,
        };
        match done {
            Ok(()) => {
                self.open_agent(then, cx);
                cx.set_global(Changed);
            }
            Err(error) => {
                self.refused = Some((Row::Foot, error.to_string()));
                cx.notify();
            }
        }
    }

    /// The open agent answers a request now, or may be asked to by the one that does; or one of its
    /// own team does, which would go with it.
    fn is_working(&self, cx: &App) -> bool {
        let working = cx.try_global::<Working>().and_then(|working| working.0.as_ref());
        working.is_some_and(|name| with_team(&self.files, name).contains(&self.open) || with_team(&self.files, &self.open).contains(name))
    }

    /// Go to the chat page, with this agent open there.
    fn chat_with(&mut self, cx: &mut Context<Self>) {
        self.close_row(cx);
        let name = self.open.clone();
        // From a turn of its own: showing a page draws this one too.
        cx.defer(move |cx| {
            ink::pick(serde_json::json!({ "page": crate::chat::CHAT_PAGE }), cx);
            cx.set_global(ChatWith(name));
        });
    }
}

/// The lines an editor shows, as few and as many: the rest scrolls in it.
const LEAST_LINES: usize = 4;
const MOST_LINES: usize = 16;

fn is_on_its_page(cx: &App) -> bool {
    cx.try_global::<view::CurrentSource>().is_some_and(|source| &*source.0.name == PAGE)
}

fn toolbox() -> Toolbox {
    crate::chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &Desk::closed(), &crate::genui::live::pieces(), &crate::canvas::canvases())
}

/// Each part this agent may be given: its name, and what it does. Reply is left out: it is always
/// there.
fn tools_for(agent: &EngineSpec, toolbox: &Toolbox) -> Vec<(String, String)> {
    // Its first line is what it is; a list for the model alone may come after.
    let about = |part: &Part| {
        let (Part::Tool(Tool { description, .. }) | Part::Artifact(Artifact { description, .. })) = part;
        let line = description.lines().next().unwrap_or_default();
        line.strip_suffix(':').and_then(|line| line.rsplit_once(". ")).map_or(line.to_string(), |(line, _)| format!("{line}."))
    };
    let mut names: Vec<&str> = Vec::new();
    for name in toolbox.parts.iter().map(Part::name).chain(toolbox.made.iter().map(|made| made.name.as_str())) {
        if name != "reply" && !names.contains(&name) {
            names.push(name);
        }
    }
    names.into_iter().filter_map(|name| Some((name.to_string(), about(&toolbox.part(name, agent)?)))).collect()
}

/// Where its files are, from its Linux machine's home folder: `dev/{name}` when it does not say.
fn folder_of(agent: &EngineSpec) -> String {
    agent.folder.clone().unwrap_or_else(|| format!("dev/{}", agent.name))
}

/// `ada-2`, or the next number nobody has.
fn free_name(name: &str, listed: &[Listed]) -> String {
    let is_free = |wanted: &String| !listed.iter().any(|listed| listed.name == *wanted);
    (2..).map(|number| format!("{name}-{number}")).find(is_free).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tools_are_the_toolboxs_own_and_each_says_what_it_does() {
        let agent: EngineSpec = serde_json::from_value(serde_json::json!({ "name": "ada", "response": { "name": "React", "keys": [["act", "what to do"]] }, "instructions": "" })).unwrap();
        let tools = tools_for(&agent, &toolbox());
        // Those made for one agent alone are among them, each once.
        assert_eq!(tools.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["theme", "app", "screen", "canvas", "live", "files", "terminal", "preview"]);
        assert!(tools.iter().all(|(_, about)| !about.is_empty()));
    }

    #[test]
    fn a_duplicate_is_offered_a_name_nobody_has() {
        let listed = ["ada", "ada-2"].map(|name| Listed { name: name.into(), about: Ok(String::new()) });
        assert_eq!(free_name("ada", &listed), "ada-3");
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn an_agent_that_began_to_work_is_not_deleted_by_a_question_put_before(cx: &mut gpui::TestAppContext) {
        crate::chat::tests::ready(cx);
        let store = crate::chat::tests::store_over(Arc::new(engine::Memory::default()));
        chat::agents::make(&store, "ada", "", "").unwrap();
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        page.update(cx, |page, window, cx| {
            page.open_agent("ada".into(), cx);
            page.ask(Asking::Delete, window, cx);
        })
        .unwrap();
        cx.update(|cx| cx.set_global(Working(Some("ada".into()))));
        page.update(cx, |page, _, cx| page.do_asked(cx)).unwrap();
        assert!(chat::agents(&store).contains(&"ada".to_string()));
        // Nor while its maker works, who may have asked it.
        chat::agents::make(&store, "bo", "", "").unwrap();
        chat::agents::set(&store, "ada", "team", "bo").unwrap();
        cx.update(|cx| cx.set_global(Working(Some("bo".into()))));
        page.update(cx, |page, _, cx| page.do_asked(cx)).unwrap();
        assert!(chat::agents(&store).contains(&"ada".to_string()));
        cx.update(|cx| cx.set_global(Working(None)));
        page.update(cx, |page, _, cx| page.do_asked(cx)).unwrap();
        assert!(!chat::agents(&store).contains(&"ada".to_string()));
    }
}
