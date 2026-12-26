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

use chat::agents::{FIRST, Given, Gone, with_team};
use chat::env::ENV;
use chat::{Desk, Note, Settings, Themes};
use dry_core::ui::measure;
use engine::tool::{Artifact, Part, Tool, Toolbox, flatten};
use engine::{EngineSpec, Error, Store};
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Pixels, Styled, Subscription, Window, div};
use gpui_component::input::{InputEvent, InputState, TextareaState};

use crate::chat::PAUSE;
use crate::chat::ink::{self, Changed, ChatWith, Working};
use crate::components::Typed;
use crate::elements::measured_px;
use crate::view;
use change::Change;
pub use change::ships;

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
    /// Phases that its file still names, from when work went in those.
    Phases,
    Retries,
    Folder,
    Place,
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

/// The agent answers a request now, or may be asked to by one that does; or one of its own team does,
/// which would go with it.
pub fn is_working(files: &Arc<dyn Store>, agent: &str) -> bool {
    ink::at_work(files).iter().any(|name| with_team(files, name).iter().any(|one| one == agent) || with_team(files, agent).contains(name))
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
    /// What its file names and it is without.
    gone: Vec<Gone>,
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
    given: Given,
    /// The quest that is not finished and needs the open agent.
    in_mission: Option<String>,
    settings: Settings,
    /// The models there are, each by the name of its file: one can be pinned here.
    models: Vec<String>,
    /// The row that is open, and the box in it when it is typed in.
    row: Option<Row>,
    editor: Option<Editor>,
    /// The row whose change was kept last, and the one that was refused, with why.
    kept: Option<Row>,
    refused: Option<(Row, String)>,
    asking: Option<Asking>,
    new_name: Entity<InputState>,
    new_about: Entity<InputState>,
    /// The person opened what stands behind "more": it stays open from one agent to the next.
    has_more: bool,
    /// Each keystroke's number: words are written only for the last one, once typing pauses.
    typed: usize,
    /// Too narrow for the list and the overview side by side.
    narrow: bool,
    /// How wide the page is.
    across: Pixels,
    is_shown: bool,
}

impl Page {
    fn new(files: Arc<dyn Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx));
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
                }
                // The app read its state again: a quest may have ended, or begun.
                (true, true) => {
                    page.look_for_missions();
                    cx.notify();
                }
                (false, false) => {}
            }
        })
        .detach();
        let mut page = Page {
            toolbox: toolbox(),
            listed: Vec::new(),
            open: cx.try_global::<ChatWith>().map_or(FIRST.to_string(), |asked| asked.0.clone()),
            shown: Err(String::new()),
            given: Given::default(),
            in_mission: None,
            settings: Settings::default(),
            models: Vec::new(),
            row: None,
            editor: None,
            kept: None,
            refused: None,
            asking: None,
            new_name: input(window, cx),
            new_about: input(window, cx),
            has_more: false,
            typed: 0,
            narrow: false,
            across: Pixels::ZERO,
            is_shown: is_on_its_page(cx),
            files,
        };
        page.read_again(cx);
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
        self.shown = chat::agents::agent_without(&self.files, &self.open).map(|(agent, gone)| Shown { agent, gone, notes }).map_err(|error| error.to_string());
        let choices = crate::models::think::choices(cx);
        self.settings = choices.app;
        // (One that cannot be asked now is left out, unless it is this agent's already.)
        self.models = choices.others.into_iter().filter(|other| other.why_not.is_none()).map(|other| other.name).collect();
        self.given = chat::agents::given(&self.files);
        self.look_for_missions();
        cx.notify();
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

    /// Show how it thinks, what it can use and how it works too, or put them away with what was typed there.
    fn show_all(&mut self, all: bool, cx: &mut Context<Self>) {
        self.close_row(cx);
        self.has_more = all;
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

    /// The agent shown goes, or is as the app ships it again: as by every other way.
    fn delete(&self, cx: &App) -> Result<(), Error> {
        let with = serde_json::json!({ "kind": "agent", "name": self.open });
        crate::with_store(cx, |store| crate::tools::call(store, "remove", with)).and_then(|said| said).map(drop).map_err(Error::Machine)
    }

    /// Do what was asked about.
    fn do_asked(&mut self, cx: &mut Context<Self>) {
        // It may have begun after the question was put: its work would go on with nothing under it.
        self.look_for_missions();
        if self.asking == Some(Asking::Delete) && self.is_needed() {
            return cx.notify();
        }
        let name = self.new_name.read(cx).value().trim().to_string();
        let about = self.new_about.read(cx).value().to_string();
        let (done, then) = match self.asking {
            Some(Asking::New) => (chat::agents::make(&self.files, &name, &about, ""), name),
            Some(Asking::Duplicate) => (chat::agents::duplicate(&self.files, &self.open, &name), name),
            // One that shipped is there again, and stays open.
            Some(Asking::Delete) => (self.delete(cx), self.open.clone()),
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

    /// Whether it cannot be deleted now: it works, or one of it works for a mission.
    fn is_needed(&self) -> bool {
        self.in_mission.is_some() || is_working(&self.files, &self.open)
    }

    /// The first mission that has one of it at work, read anew.
    fn look_for_missions(&mut self) {
        self.in_mission = Some(&self.open).filter(|name| chat::roles::may_join(&self.files, name)).and_then(|name| chat::mission::with(&self.files, name).into_iter().next());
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

/// Each part this agent may be given, and each single call its own line names (`files.open`): its name,
/// and what it does. Reply is left out: it is always
/// there; and `env`, which comes with the terminal, and what only who works for a mission has.
fn tools_for(store: &dyn Store, agent: &EngineSpec, toolbox: &Toolbox) -> Vec<(String, String)> {
    // Its first line is what it is; a list for the model alone may come after.
    let about = |part: &Part| {
        let (Part::Tool(Tool { description, .. }) | Part::Artifact(Artifact { description, .. })) = part;
        let line = description.lines().next().unwrap_or_default();
        line.strip_suffix(':').and_then(|line| line.rsplit_once(". ")).map_or(line.to_string(), |(line, _)| format!("{line}."))
    };
    let mut names: Vec<&str> = Vec::new();
    for name in toolbox.parts.iter().map(Part::name).chain(toolbox.made.iter().map(|made| made.name.as_str())) {
        if name != "reply" && name != ENV && !chat::mission::tools::GROUPS.contains(&name) && !names.contains(&name) {
            names.push(name);
        }
    }
    let own: Vec<String> = chat::own::every(store).into_iter().filter(|(_, read)| read.is_ok()).map(|(name, _)| name).collect();
    names.extend(own.iter().map(String::as_str));
    let single = |name: &String| flatten(&toolbox.part(name.split_once('.')?.0, agent, store)?, "").into_iter().find(|tool| tool.name == *name);
    let whole = names.into_iter().filter_map(|name| Some((name.to_string(), about(&toolbox.part(name, agent, store)?))));
    whole.chain(agent.tools.iter().filter_map(single).map(|tool| (tool.name, tool.description))).collect()
}

/// Where its files are, from the home folder of the place it works in: `dev/{name}` when it does not say.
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

    fn files() -> Arc<dyn Store> {
        chat::over_shipped(Arc::new(engine::Markdown::new(Arc::new(engine::Memory::default()))))
    }

    #[test]
    fn the_tools_are_the_toolboxs_own_and_each_says_what_it_does() {
        let agent: EngineSpec = serde_json::from_value(serde_json::json!({ "name": "ada", "response": { "name": "React", "keys": [["act", "what to do"]] }, "instructions": "" })).unwrap();
        let tools = tools_for(files().as_ref(), &agent, &toolbox());
        // Those made for one agent alone are among them, each once; what a mission's agents have is nothing an agent of a chat has.
        assert_eq!(tools.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["theme", "app", "screen", "canvas", "live", "files", "terminal", "preview"]);
        assert!(tools.iter().all(|(_, about)| !about.is_empty()));
    }

    #[test]
    fn a_single_call_that_an_agents_line_names_is_there_to_be_switched_off_and_one_misspelt_is_not() {
        let agent: EngineSpec = serde_json::from_value(serde_json::json!({ "name": "ada", "tools": ["files.open", "files.wirte"], "response": { "name": "React", "keys": [["act", "what to do"]] }, "instructions": "" })).unwrap();
        let names: Vec<String> = tools_for(files().as_ref(), &agent, &toolbox()).into_iter().map(|(name, _)| name).collect();
        assert!(names.contains(&"files.open".to_string()) && !names.contains(&"files.wirte".to_string()), "{names:?}");
    }

    #[test]
    fn a_duplicate_is_offered_a_name_nobody_has() {
        let listed = ["ada", "ada-2"].map(|name| Listed { name: name.into(), about: Ok(String::new()) });
        assert_eq!(free_name("ada", &listed), "ada-3");
    }

    /// Only who it is stands there at first; the rest once it is opened, or needs the person.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn the_rest_of_an_agent_is_shown_once_it_is_opened_or_something_there_is_wrong(cx: &mut gpui::TestAppContext) {
        crate::chat::tests::ready(cx);
        let store = crate::chat::tests::store_over(Arc::new(engine::Memory::default()));
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        let shows = |page: &mut Page, cx: &App| page.shows_all(&page.shown.as_ref().unwrap().agent, cx);
        page.update(cx, |page, _, cx| {
            assert!(!shows(page, cx));
            page.refused = Some((Row::Description, "no".into()));
            assert!(!shows(page, cx), "that row is in sight already");
            page.refused = Some((Row::Skills, "no".into()));
            assert!(shows(page, cx));
            page.refused = None;
            page.show_all(true, cx);
            assert!(shows(page, cx));
            page.show_all(false, cx);
            assert!(!shows(page, cx));
        })
        .unwrap();
        chat::agents::set(&store, FIRST, "tools", "files, gone").unwrap();
        page.update(cx, |page, _, cx| {
            page.read_again(cx);
            assert!(shows(page, cx), "a tool the app has not is turned off there");
        })
        .unwrap();
    }

    /// The agents of a state of this test's own, which the page's calls reach too.
    #[cfg(not(target_family = "wasm"))]
    fn state_of(test: &str, cx: &mut gpui::TestAppContext) -> Arc<dyn Store> {
        let folder = std::env::temp_dir().join(format!("dry-agents-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        cx.update(|cx| cx.set_global(crate::StateSource::Folder(folder.clone())));
        ink::files_in(&folder)
    }

    /// Whichever way one is removed, the same goes and the same stays: what is written down of its places goes
    /// with one that is all the person's; one that ships keeps its chat.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn the_page_removes_an_agent_as_every_other_way_does(cx: &mut gpui::TestAppContext) {
        crate::chat::tests::ready(cx);
        let store = state_of("removed", cx);
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        let said = |agent: &str| store.append(agent, &[engine::Message::now(engine::Role::Person, "hello")]).unwrap();
        let places = |cx: &App| crate::with_store(cx, |store| String::from_utf8(store.read_bytes("environments.json").unwrap().unwrap()).unwrap()).unwrap();
        for by_the_page in [true, false] {
            let remove = |name: &str, cx: &mut gpui::TestAppContext| match by_the_page {
                true => page.update(cx, |page, window, cx| {
                    page.open_agent(name.into(), cx);
                    page.ask(Asking::Delete, window, cx);
                    page.do_asked(cx);
                    assert!(page.refused.is_none(), "{:?}", page.refused.as_ref().map(|(_, why)| why));
                }).unwrap(),
                false => cx.update(|cx| crate::with_store(cx, |store| crate::tools::call(store, "remove", serde_json::json!({ "kind": "agent", "name": name }))).unwrap().map(drop).unwrap()),
            };
            chat::agents::make(&store, "ada", "", "").unwrap();
            chat::agents::set(&store, FIRST, "description", "Mine.").unwrap();
            said(FIRST);
            cx.update(|cx| crate::with_store(cx, |store| store.write_bytes("environments.json", b"{\"ada\": {}, \"bo\": {}}")).unwrap().unwrap());
            assert!(cx.update(|cx| places(cx)).contains("ada"));
            remove("ada", cx);
            remove(FIRST, cx);
            let left = cx.update(|cx| places(cx));
            assert!(!left.contains("ada") && left.contains("bo"), "{left}");
            assert!(!chat::agents(&store).contains(&"ada".to_string()) && crate::kinds::is_as_shipped(&store, "agent", FIRST));
            assert!(!store.messages(FIRST).unwrap().is_empty(), "its chat stays");
        }
    }

    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn an_agent_that_began_to_work_is_not_deleted_by_a_question_put_before(cx: &mut gpui::TestAppContext) {
        crate::chat::tests::ready(cx);
        let store = state_of("at-work", cx);
        chat::agents::make(&store, "ada", "", "").unwrap();
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        page.update(cx, |page, window, cx| {
            page.open_agent("ada".into(), cx);
            page.ask(Asking::Delete, window, cx);
        })
        .unwrap();
        let first = cx.update(|cx| ink::begins(&store, "ada", cx));
        page.update(cx, |page, _, cx| page.do_asked(cx)).unwrap();
        assert!(chat::agents(&store).contains(&"ada".to_string()));
        // Nor while its maker works, who may have asked it.
        chat::agents::make(&store, "bo", "", "").unwrap();
        chat::agents::set(&store, "ada", "team", "bo").unwrap();
        let second = cx.update(|cx| ink::begins(&store, "bo", cx));
        cx.update(|cx| ink::ends(first, cx));
        page.update(cx, |page, _, cx| page.do_asked(cx)).unwrap();
        assert!(chat::agents(&store).contains(&"ada".to_string()));
        cx.update(|cx| ink::ends(second, cx));
        page.update(cx, |page, _, cx| page.do_asked(cx)).unwrap();
        assert!(!chat::agents(&store).contains(&"ada".to_string()));
    }

    /// A file from when work went in phases opens. Where it waited for the person it does not start, the page says so,
    /// and a press takes the lines out.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn an_agent_with_phases_opens_and_one_that_waited_after_one_starts_once_the_person_takes_that_out(cx: &mut gpui::TestAppContext) {
        crate::chat::tests::ready(cx);
        let store = state_of("phases", cx);
        chat::agents::make(&store, "ada", "Writes.", "").unwrap();
        chat::agents::set(&store, "ada", "phases", "design, build").unwrap();
        chat::agents::set(&store, "ada", "ask", "design").unwrap();
        let starts = || {
            let themes = Arc::new(std::sync::Mutex::new(chat::Themes::of(Vec::new())));
            chat::engine(&store, &chat::toolbox(themes, &chat::Desk::closed()), "ada", Arc::new(engine::Scripted::new([""; 0]))).map(|_| ()).map_err(|problem| problem.to_string())
        };
        assert!(starts().unwrap_err().contains("would not wait for your word"));
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        page.update(cx, |page, _, cx| {
            page.open_agent("ada".into(), cx);
            assert!(page.shown.as_ref().is_ok_and(|shown| shown.agent.ask == ["design"]));
            page.change(Row::Phases, Change::NoPhases, cx);
        })
        .unwrap();
        assert_eq!((starts(), chat::agents::named(&store, "ada", "phases").unwrap()), (Ok(()), Vec::new()));
    }

    /// Nor while one of it works for a mission; once that one is done, it goes.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn an_agent_that_works_for_a_mission_is_not_deleted_before_it_is_done(cx: &mut gpui::TestAppContext) {
        use chat::mission::{self, Agent, May, Stands};
        crate::chat::tests::ready(cx);
        let store = state_of("in-a-mission", cx);
        chat::agents::make(&store, "ada", "Writes.", "").unwrap();
        chat::agents::set(&store, "ada", "team", "may join").unwrap();
        let name = mission::begin(&store, "Write a poem.", None, May::default(), Vec::new(), None).unwrap().name;
        mission::change(&store, &name, |mission| Ok(mission.crew.push(Agent { name: "poet".into(), role: "ada".into(), ..Agent::default() }))).unwrap();
        let page = cx.add_window(|window, cx| Page::new(store.clone(), window, cx));
        let delete = |cx: &mut gpui::TestAppContext| {
            page.update(cx, |page, window, cx| {
                page.open_agent("ada".into(), cx);
                page.ask(Asking::Delete, window, cx);
                page.do_asked(cx);
                page.in_mission.clone()
            })
            .unwrap()
        };
        assert_eq!(delete(cx), Some(name.clone()));
        assert!(chat::agents(&store).contains(&"ada".to_string()));
        mission::change(&store, &name, |mission| Ok(mission.crew.iter_mut().for_each(|one| one.stands = Stands::Done))).unwrap();
        delete(cx);
        assert!(!chat::agents(&store).contains(&"ada".to_string()));
    }
}
