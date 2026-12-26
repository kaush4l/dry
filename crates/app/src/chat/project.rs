//! project.rs: what an agent's folder, in an instance or on this computer, is to the person: its files, the ones open in
//! an editor, what goes on in it, and the app it serves. What is done with them is here; how they
//! are drawn is in `side.rs`.
//!
//! ```text
//! every LOOK, while the chat is shown ─► work::stands ─► it runs? ─► act("runs") ─► a port that is new?
//!                                                                   act("look") ─► the files    └─► Preview
//! a press on a file ─► act("read") ─► an editor ─► Save ─► act("read"): as it was? ─► act("write")
//!                                                                      └─ changed meanwhile: the person is asked
//! ```
//!
//! What is open is one state for both: a file the agent opens is listed with the person's, and one
//! the person opens is in the agent's prompt (`Page::told_the_agent`).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use chat::Machine;
use gpui::{AppContext, Context, Entity, Window};
use gpui_component::input::{EditorState, InputEvent};
use serde::Deserialize;
use serde_json::{Value, json};

use super::draw::Room;
use super::{Page, Tab};
use crate::sessions::work::{self, Stands};

/// How often the place is asked what goes on in it, while the chat is shown.
const LOOK: Duration = Duration::from_millis(1500);
/// Of so many looks, one reads the folder too: a file made in the terminal is listed by then.
const LOOKS_AT_FILES: usize = 3;

/// An entry of the folder, as `look` gives it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entry {
    pub path: String,
    #[serde(default, rename = "dir")]
    pub is_folder: bool,
    #[serde(default)]
    pub size: u64,
}

/// A command that goes on, or did, as `runs` gives it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Run {
    pub name: String,
    pub command: String,
    pub state: String,
    #[serde(default)]
    pub code: Option<i32>,
    #[serde(default)]
    pub ports: Vec<u16>,
    #[serde(default)]
    pub last: Vec<String>,
}

/// A file that is open: for the agent, the person, or both.
pub struct Open {
    pub path: String,
    /// Its text, once the person looked at it.
    pub editor: Option<Editor>,
    /// It is in the agent's prompt.
    pub is_agents: bool,
    /// The person opened it.
    pub is_persons: bool,
}

pub struct Editor {
    pub state: Entity<EditorState>,
    /// The text as the file had it when it was last read or written here.
    pub saved: String,
    pub is_changed: bool,
}

impl Open {
    pub fn is_changed(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| editor.is_changed)
    }
}

/// What the person is asked about a file before it is lost.
#[derive(Clone, PartialEq)]
pub enum Asks {
    /// It is closed, and not saved.
    Closing(String),
    /// It is saved, and was changed by another meanwhile.
    Changed(String),
}

/// What the preview shows, as the page last said.
#[derive(Clone, Default, PartialEq)]
pub struct Preview {
    pub port: Option<u16>,
    pub path: String,
    pub errors: Vec<String>,
    /// Another site's address, whose link was pressed in it: opened only from here.
    pub link: Option<String>,
}

pub struct Project {
    /// The machine its folder is in, and that machine's home folder.
    pub machine: Machine,
    pub home: String,
    /// Its real path: `/home/user/dev/ada`.
    pub folder: String,
    pub entries: Vec<Entry>,
    pub expanded: BTreeSet<String>,
    pub open: Vec<Open>,
    /// The file in the editor.
    pub shown: Option<String>,
    pub runs: Vec<Run>,
    /// Every port that it may look at: its own runs', and what no agent started.
    pub listening: Vec<u16>,
    pub preview: Preview,
    pub is_phone: bool,
    /// A port that answered while the preview was not in sight.
    pub offered: Option<u16>,
    pub asks: Option<Asks>,
    /// The terminal in its folder, by its name in `terminals`.
    pub terminal: Option<String>,
    /// What went wrong last, or what was done.
    pub note: Option<String>,
    /// A request of its agent ended: what is shown of its files is read again when it is next drawn.
    pub is_stale: bool,
}

impl Project {
    fn of(folder: &chat::Folder) -> Self {
        Project {
            machine: folder.machine,
            home: folder.home.clone(),
            folder: format!("{}/{}", folder.home.trim_end_matches('/'), folder.path),
            entries: Vec::new(),
            expanded: BTreeSet::new(),
            open: Vec::new(),
            shown: None,
            runs: Vec::new(),
            listening: Vec::new(),
            preview: Preview::default(),
            is_phone: false,
            offered: None,
            asks: None,
            terminal: None,
            note: None,
            is_stale: false,
        }
    }

    /// The agent works in this folder from now on. What the person typed and did not save
    /// comes along, to be saved there; all else that is known is of the folder before.
    fn moves_to(&mut self, folder: &chat::Folder) {
        let now = Project::of(folder);
        if (self.machine, &self.folder) == (now.machine, &now.folder) {
            return;
        }
        let before = std::mem::replace(self, now);
        self.open = before.open.into_iter().filter(Open::is_changed).map(|open| Open { is_agents: false, is_persons: true, ..open }).collect();
        self.shown = before.shown.filter(|shown| self.file(shown).is_some()).or_else(|| self.open.first().map(|open| open.path.clone()));
        self.is_phone = before.is_phone;
    }

    fn has_unsaved(&self) -> bool {
        self.open.iter().any(Open::is_changed)
    }

    pub fn file(&self, path: &str) -> Option<&Open> {
        self.open.iter().find(|open| open.path == path)
    }

    fn file_mut(&mut self, path: &str) -> Option<&mut Open> {
        self.open.iter_mut().find(|open| open.path == path)
    }

    /// The files the agent has open now: listed with the person's. One it closed goes, unless the
    /// person looks at it too.
    fn agent_has(&mut self, paths: &[String]) {
        for open in &mut self.open {
            open.is_agents = paths.contains(&open.path);
        }
        self.open.retain(|open| open.is_agents || open.is_persons);
        for path in paths {
            if self.file(path).is_none() {
                self.open.push(Open { path: path.clone(), editor: None, is_agents: true, is_persons: false });
            }
        }
    }

    /// The folders to list besides the first: the unfolded ones whose own folders are unfolded too.
    fn listed(&self) -> Vec<String> {
        let is_seen = |path: &&String| path.match_indices('/').all(|(at, _)| self.expanded.contains(&path[..at]));
        self.expanded.iter().filter(is_seen).cloned().collect()
    }

    /// The entries as they are shown: what is in a folder right under it.
    pub fn tree(&self) -> Vec<&Entry> {
        let mut inside: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
        for entry in &self.entries {
            let above = entry.path.rsplit_once('/').map_or("", |(above, _)| above);
            inside.entry(above).or_default().push(entry);
        }
        let mut shown = Vec::new();
        self.under("", &inside, &mut shown);
        shown
    }

    fn under<'a>(&'a self, folder: &str, inside: &BTreeMap<&str, Vec<&'a Entry>>, shown: &mut Vec<&'a Entry>) {
        for entry in inside.get(folder).into_iter().flatten() {
            shown.push(entry);
            if entry.is_folder && self.expanded.contains(&entry.path) {
                self.under(&entry.path, inside, shown);
            }
        }
    }

    /// Keep what goes on now. A port that did not answer before is given back: dry's own preview
    /// is the first to want it.
    fn goes_on(&mut self, runs: Vec<Run>, listening: Vec<u16>) -> Option<u16> {
        let new = listening.iter().copied().find(|port| !self.listening.contains(port));
        (self.runs, self.listening) = (runs, listening);
        if self.offered.is_some_and(|port| !self.listening.contains(&port)) {
            self.offered = None;
        }
        new
    }
}

/// The text a file is saved with is not what it had when it was read.
fn was_changed(saved: &str, now: &str) -> bool {
    saved != now
}

impl Page {
    /// The project of the agent shown; none for one without a folder.
    pub(super) fn project(&self) -> Option<&Project> {
        self.projects.get(&self.open)
    }

    pub(super) fn project_mut(&mut self) -> Option<&mut Project> {
        self.projects.get_mut(&self.open)
    }

    /// Some file of any agent is changed and not saved.
    pub(super) fn has_unsaved(&self) -> bool {
        self.projects.values().any(Project::has_unsaved)
    }

    /// What was read of the agent says which folder is its own, and what it has open.
    pub(super) fn see_folder(&mut self, folder: Option<&chat::Folder>) {
        let Some(folder) = folder else {
            self.nowhere = None;
            // It works in none any more. What is typed and not saved stays, with its folder, until it is.
            if !self.project().is_some_and(Project::has_unsaved) {
                self.projects.remove(&self.open);
            }
            return;
        };
        self.nowhere = folder.problem.clone();
        let opened: Vec<String> = folder.entries.iter().filter(|entry| entry.is_open && !entry.is_folder).map(|entry| entry.path.clone()).collect();
        let project = self.projects.entry(self.open.clone()).or_insert_with(|| Project::of(folder));
        project.moves_to(folder);
        if project.entries.is_empty() {
            let known = |entry: &chat::Entry| Entry { path: entry.path.trim_end_matches('/').to_string(), is_folder: entry.is_folder, size: entry.size };
            project.entries = folder.entries.iter().map(known).collect();
        }
        project.agent_has(&opened);
    }

    /// The one place where a file the person opened or closed is told to the agent.
    fn told_the_agent(&mut self, path: &str, is_open: bool, cx: &mut Context<Self>) {
        let told = if is_open { chat::open_for(&self.files, &self.tools, &self.open, path, false) } else { chat::close_for(&self.files, &self.tools, &self.open, path) };
        match told {
            Ok(()) => self.preview(cx),
            Err(problem) => self.note(problem.to_string(), cx),
        }
    }

    // ── Looking ──────────────────────────────────────────────────────────

    /// Ask the instance, for as long as the page is there, what goes on in it.
    pub(super) fn keep_looking(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |page, cx| {
            let mut looks = 0;
            loop {
                cx.background_executor().timer(LOOK).await;
                let Ok(is_looked_at) = page.update(cx, |page, cx| page.is_shown && page.sees_instance(cx)) else { return };
                looks += 1;
                if !is_looked_at {
                    // Files may wait for it: they are listed too, and nothing is started for that.
                    let Ok(()) = page.update(cx, |page, cx| if page.is_shown && looks % LOOKS_AT_FILES == 1 && page.is_at_rest() { page.look(cx) }) else { return };
                    continue;
                }
                let Ok((agent, machine, folder)) = page.update(cx, |page, _| (page.open.clone(), page.machine(), page.folder())) else { return };
                let runs = work::act(machine, &folder, "runs", json!({}), cx).await;
                let saw = |page: &mut Page, cx: &mut Context<Page>| if page.open == agent { page.saw_runs(runs, cx) };
                let Ok(()) = page.update(cx, saw) else { return };
                if looks % LOOKS_AT_FILES == 1 {
                    let Ok(()) = page.update(cx, |page, cx| page.look_or_settle(cx)) else { return };
                }
                #[cfg(target_family = "wasm")]
                see_preview(&page, cx).await;
            }
        })
        .detach();
    }

    /// The machine runs: where a new agent's folder is still to be found free, that comes first, so that
    /// what the person puts in it is where the agent will work.
    fn look_or_settle(&mut self, cx: &mut Context<Self>) {
        if !chat::agents::agent(&self.files, &self.open).is_ok_and(|agent| agent.new_folder) {
            return self.look(cx);
        }
        let (files, tools, name) = (self.files.clone(), self.tools.clone(), self.open.clone());
        super::ink::work(cx, move || async move { chat::settle(&files, &tools, &name).await }, |page, settled, cx| match settled {
            Ok(()) => page.preview(cx),
            Err(problem) => page.note(problem.to_string(), cx),
        });
    }

    /// The machine the agent shown works in.
    pub(super) fn machine(&self) -> Machine {
        self.project().map(|project| project.machine).unwrap_or_default()
    }

    /// How the place the agent shown works in stands now.
    pub(super) fn stands_now(&self, cx: &mut Context<Self>) -> Stands {
        match &self.nowhere {
            Some(why) => Stands::Nowhere(why.clone()),
            None => work::stands(self.machine(), &self.folder(), cx),
        }
    }

    /// The folder of the agent shown, whole; empty for one without.
    fn folder(&self) -> String {
        self.project().map(|project| project.folder.clone()).unwrap_or_default()
    }

    /// Its instance does not run: what is known of its files is what was seen last, and what waits for it.
    fn is_at_rest(&self) -> bool {
        self.project().is_some() && matches!(self.stands, Stands::None | Stands::Stopped(_))
    }

    /// The same, kept for the drawing. True when the agent has a project in it and it is there.
    pub(super) fn sees_instance(&mut self, cx: &mut Context<Self>) -> bool {
        let now = self.stands_now(cx);
        if self.stands != now {
            // Another instance, or none: what was seen of the last is gone. (Of this computer, or while
            // an agent on it is shown, nothing is: the instance goes on.)
            let is_of_an_instance = !matches!(now, Stands::Here | Stands::Nowhere(_));
            if let (Stands::Runs(_), true) = (&self.stands, is_of_an_instance) {
                for project in self.projects.values_mut().filter(|project| project.machine == Machine::Sandbox) {
                    (project.runs, project.listening, project.terminal) = (Vec::new(), Vec::new(), None);
                    (project.preview, project.offered) = (Preview::default(), None);
                }
            }
            self.stands = now;
            cx.notify();
        }
        self.stands.is_there() && self.project().is_some()
    }

    fn saw_runs(&mut self, came: Result<Value, String>, cx: &mut Context<Self>) {
        let Ok(came) = came else { return };
        let runs: Vec<Run> = serde_json::from_value(came["runs"].clone()).unwrap_or_default();
        let listening: Vec<u16> = serde_json::from_value(came["listening"].clone()).unwrap_or_default();
        let Some(project) = self.project_mut() else { return };
        if project.runs == runs && project.listening == listening {
            return;
        }
        let new = project.goes_on(runs, listening);
        match new {
            Some(port) if self.has_preview() && self.machine() == Machine::Sandbox => self.offer(port, cx),
            // On this computer it is opened in another program: said, and not put in anyone's way.
            Some(port) if self.has_preview() => self.offer_only(port),
            _ => {}
        }
        cx.notify();
    }

    /// What answers on a port can be looked at: inside the app where a page can lay another over itself,
    /// and on this computer in the person's own browser.
    pub(super) fn has_preview(&self) -> bool {
        self.project().is_some_and(|project| match project.machine {
            Machine::Sandbox => crate::host::HAS_PREVIEW,
            Machine::Computer => self.stands == Stands::Here,
        })
    }

    fn offer_only(&mut self, port: u16) {
        if self.tab != Tab::Preview && let Some(project) = self.project_mut() {
            project.offered = Some(port);
        }
    }

    /// Something began to answer on `port`: the preview shows it, when it does not take the
    /// person's place in a file or, on a narrow page, from the messages; else it is offered.
    fn offer(&mut self, port: u16, cx: &mut Context<Self>) {
        let is_editing = self.tab == Tab::File || (self.tab == Tab::Files && self.room != Room::Project);
        let is_in_sight = self.tab == Tab::Preview;
        if self.room != Room::One && !is_editing && !is_in_sight {
            self.tab = Tab::Preview;
        } else if !is_in_sight && let Some(project) = self.project_mut() {
            project.offered = Some(port);
        }
        self.show_port(port, cx);
    }

    /// Read the folder's entries, with those of the folders unfolded.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project() else { return };
        let given = json!({ "expanded": project.listed(), "open": [] });
        self.act("look", given, cx, |page, came, cx| {
            let Ok(came) = came else { return };
            let entries: Vec<Entry> = serde_json::from_value(came["tree"].clone()).unwrap_or_default();
            if let Some(project) = page.project_mut().filter(|project| project.entries != entries) {
                project.entries = entries;
                cx.notify();
            }
        });
    }

    /// Ask the instance for something, and do `then` with what came, if the same agent is shown.
    fn act(&self, what: &'static str, given: Value, cx: &mut Context<Self>, then: impl FnOnce(&mut Page, Result<Value, String>, &mut Context<Page>) + 'static) {
        let (agent, machine, folder) = (self.open.clone(), self.machine(), self.folder());
        cx.spawn(async move |page, cx| {
            let came = work::act(machine, &folder, what, given, cx).await;
            // The page is gone only when the window is.
            let _ = page.update(cx, |page, cx| {
                if page.open == agent {
                    then(page, came, cx);
                }
            });
        })
        .detach();
    }

    fn note(&mut self, note: String, cx: &mut Context<Self>) {
        if let Some(project) = self.project_mut() {
            project.note = Some(note);
        }
        cx.notify();
    }

    // ── Its files ────────────────────────────────────────────────────────

    /// Show what is in a folder, or fold it.
    pub(super) fn unfold_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project_mut() else { return };
        if !project.expanded.remove(path) {
            project.expanded.insert(path.to_string());
        }
        self.look(cx);
        cx.notify();
    }

    /// Show a file in the editor. One that is open stays as it is there.
    pub(super) fn open_file(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = if self.room == Room::Project { Tab::File } else { Tab::Files };
        let Some(project) = self.project_mut() else { return };
        project.note = None;
        if project.file(path).is_none() {
            project.open.push(Open { path: path.to_string(), editor: None, is_agents: false, is_persons: true });
            self.told_the_agent(path, true, cx);
        }
        let Some(project) = self.project_mut() else { return };
        project.shown = Some(path.to_string());
        if let Some(open) = project.file_mut(path) {
            open.is_persons = true;
        }
        let is_read = project.file(path).is_some_and(|open| open.editor.is_some());
        if !is_read {
            self.read_file(path, window, cx);
        }
        cx.notify();
    }

    /// Read a file anew into its editor; what was typed there and not saved is gone.
    pub(super) fn read_file(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project() else { return };
        let (machine, folder, given, agent, path) = (project.machine, project.folder.clone(), json!({ "folder": project.folder, "path": path }), self.open.clone(), path.to_string());
        cx.spawn_in(window, async move |page, cx| {
            let came = {
                let mut cx = (**cx).clone();
                work::act(machine, &folder, "read", given, &mut cx).await
            };
            let _ = page.update_in(cx, |page, window, cx| {
                if page.open != agent {
                    return;
                }
                match came {
                    Ok(came) => page.edit(&path, came["text"].as_str().unwrap_or_default(), window, cx),
                    Err(problem) => {
                        page.forget_file(&path, cx);
                        page.note(problem, cx);
                    }
                }
            });
        })
        .detach();
    }

    /// Put the file's text in an editor of its own.
    pub(super) fn edit(&mut self, path: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = cx.new(|cx| EditorState::new(window, cx).line_number(true).soft_wrap(false).default_value(text.to_string()));
        let typed = path.to_string();
        cx.subscribe(&state, move |page: &mut Page, state, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let now = state.read(cx).value();
            let Some(editor) = page.project_mut().and_then(|project| project.file_mut(&typed)).and_then(|open| open.editor.as_mut()) else { return };
            editor.is_changed = *now != *editor.saved;
            cx.notify();
        })
        .detach();
        let Some(project) = self.project_mut() else { return };
        project.asks = None;
        if let Some(open) = project.file_mut(path) {
            open.editor = Some(Editor { state, saved: text.to_string(), is_changed: false });
        }
        cx.notify();
    }

    /// Keep what the editor holds, unless another changed the file since it was read.
    pub(super) fn save_file(&mut self, path: &str, is_sure: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project() else { return };
        let Some(editor) = project.file(path).and_then(|open| open.editor.as_ref()) else { return };
        let (folder, path, saved, text) = (project.folder.clone(), path.to_string(), editor.saved.clone(), editor.state.read(cx).value().to_string());
        let (agent, machine) = (self.open.clone(), project.machine);
        cx.spawn(async move |page, cx| {
            let now = work::act(machine, &folder, "read", json!({ "folder": folder, "path": path }), cx).await;
            let now = now.ok().and_then(|now| now["text"].as_str().map(str::to_string));
            // (One that is not there any more is written again.)
            let changed = now.filter(|now| !is_sure && was_changed(&saved, now) && *now != text);
            let wrote = match &changed {
                Some(_) => Ok(Value::Null),
                None => work::act(machine, &folder, "write", json!({ "folder": folder, "path": path, "text": text }), cx).await,
            };
            let _ = page.update(cx, |page, cx| {
                let Some(project) = page.projects.get_mut(&agent) else { return };
                match (wrote, changed) {
                    (_, Some(_)) => project.asks = Some(Asks::Changed(path)),
                    (Err(problem), None) => project.note = Some(problem),
                    (Ok(_), None) => {
                        (project.asks, project.note) = (None, None);
                        if let Some(editor) = project.file_mut(&path).and_then(|open| open.editor.as_mut()) {
                            // Typing may have gone on meanwhile.
                            editor.is_changed = *editor.state.read(cx).value() != *text;
                            editor.saved = text;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Close a file; one that is not saved is asked about first.
    pub(super) fn close_file(&mut self, path: &str, is_sure: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project_mut() else { return };
        if !is_sure && project.file(path).is_some_and(Open::is_changed) {
            project.shown = Some(path.to_string());
            project.asks = Some(Asks::Closing(path.to_string()));
            self.tab = if self.room == Room::Project { Tab::File } else { Tab::Files };
            return cx.notify();
        }
        self.forget_file(path, cx);
        self.told_the_agent(path, false, cx);
    }

    fn forget_file(&mut self, path: &str, cx: &mut Context<Self>) {
        let Some(project) = self.project_mut() else { return };
        project.asks = None;
        if let Some(open) = project.file_mut(path) {
            (open.editor, open.is_persons) = (None, false);
        }
        // The agent's stays listed: it is still in its prompt.
        project.open.retain(|open| open.is_agents || open.path != path);
        if project.shown.as_deref() == Some(path) {
            project.shown = project.open.iter().rev().find(|open| open.editor.is_some()).map(|open| open.path.clone());
            if project.shown.is_none() && self.tab == Tab::File {
                self.tab = Tab::Files;
            }
        }
        cx.notify();
    }

    pub(super) fn not_asked(&mut self, cx: &mut Context<Self>) {
        if let Some(project) = self.project_mut() {
            project.asks = None;
        }
        cx.notify();
    }

    /// The agent's request ended: files it may have changed are read again, unless the person's
    /// own changes would be lost; and its app is loaded again.
    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.project() else { return };
        let (machine, folder) = (project.machine, project.folder.clone());
        let read: Vec<String> = project.open.iter().filter(|open| open.editor.is_some() && !open.is_changed()).map(|open| open.path.clone()).collect();
        let agent = self.open.clone();
        for path in read {
            let (given, agent, folder) = (json!({ "folder": folder, "path": path }), agent.clone(), folder.clone());
            cx.spawn_in(window, async move |page, cx| {
                let came = {
                    let mut cx = (**cx).clone();
                    work::act(machine, &folder, "read", given, &mut cx).await
                };
                let _ = page.update_in(cx, |page, window, cx| {
                    let Some(open) = page.projects.get(&agent).and_then(|project| project.file(&path)).filter(|_| page.open == agent) else { return };
                    let is_other = |text: &str| open.editor.as_ref().is_some_and(|editor| !editor.is_changed && was_changed(&editor.saved, text));
                    if let Some(text) = came.ok().and_then(|came| came["text"].as_str().map(str::to_string)).filter(|text| is_other(text)) {
                        page.edit(&path, &text, window, cx);
                    }
                });
            })
            .detach();
        }
        if let Some(port) = self.project().and_then(|project| project.preview.port).filter(|_| self.tab == Tab::Preview) {
            self.show_port(port, cx);
        }
        self.look(cx);
    }

    // ── What goes on ─────────────────────────────────────────────────────

    /// Suspend, resume or stop a command, by its name.
    pub(super) fn change_run(&mut self, what: &'static str, name: &str, cx: &mut Context<Self>) {
        self.act(what, json!({ "name": name }), cx, |page, came, cx| {
            if let Err(problem) = came {
                return page.note(problem, cx);
            }
            page.act("runs", json!({}), cx, |page, came, cx| page.saw_runs(came, cx));
        });
    }

    /// The terminal in the agent's folder: opened when it is first shown, and anew when its shell ended.
    pub(super) fn open_terminal(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.project().map(|project| project.folder.clone()) else { return };
        let opened = match self.stands.clone() {
            Stands::Runs(id) => crate::host::terminal_in(&id, &self.open, &folder, cx),
            Stands::Here => work::terminal_in_folder(&folder, cx),
            _ => return,
        };
        if let Some(project) = self.project_mut() {
            match opened {
                Ok(name) => project.terminal = Some(name),
                Err(problem) => project.note = Some(problem),
            }
        }
        cx.notify();
    }

    /// The person wants the instance here, or started again: as the server page's button asks for it.
    pub(super) fn use_instance(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.problem = None;
        if let Some(id) = id {
            super::ink::pick(json!({ "session": id }), cx);
        }
        self.start(true, cx);
    }

    // ── The preview ──────────────────────────────────────────────────────

    /// Open what answers on `port`, or load it again.
    #[cfg(target_family = "wasm")]
    pub(super) fn show_port(&mut self, port: u16, cx: &mut Context<Self>) {
        let (Stands::Runs(id), agent, folder) = (self.stands.clone(), self.open.clone(), self.folder()) else { return };
        let Some(project) = self.project_mut() else { return };
        let path = if project.preview.port == Some(port) { project.preview.path.clone() } else { String::new() };
        project.preview.port = Some(port);
        cx.notify();
        cx.spawn(async move |page, cx| {
            let shown = crate::host::preview::show(&id, &folder, port, &path, cx).await;
            let _ = page.update(cx, |page, cx| {
                if page.open == agent {
                    if let Some(project) = page.project_mut() {
                        project.note = shown.err();
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The person opens the address the app links to, in a new tab, or not (`None`).
    #[cfg(target_family = "wasm")]
    pub(super) fn leave(&mut self, address: Option<&str>, cx: &mut Context<Self>) {
        if let Stands::Runs(id) = &self.stands {
            crate::host::preview::leave(id, &self.folder(), address);
        }
        if let Some(project) = self.project_mut() {
            project.preview.link = None;
        }
        cx.notify();
    }

    #[cfg(not(target_family = "wasm"))]
    pub(super) fn show_port(&mut self, _port: u16, _cx: &mut Context<Self>) {}

    #[cfg(target_family = "wasm")]
    pub(super) fn download(&mut self, cx: &mut Context<Self>) {
        let (Stands::Runs(id), Some(project)) = (self.stands.clone(), self.project()) else { return };
        let (folder, name) = (project.folder.clone(), self.open.clone());
        cx.spawn(async move |page, cx| {
            if let Err(problem) = crate::host::preview::download(&id, &folder, &name).await {
                let _ = page.update(cx, |page, cx| page.note(problem, cx));
            }
        })
        .detach();
    }

    #[cfg(target_family = "wasm")]
    pub(super) fn upload(&mut self, cx: &mut Context<Self>) {
        let (Stands::Runs(id), Some(project)) = (self.stands.clone(), self.project()) else { return };
        let uploading = crate::host::preview::upload(&id, &project.folder);
        cx.spawn(async move |page, cx| {
            let came = uploading.await;
            let _ = page.update(cx, |page, cx| {
                match came {
                    Ok(0) => {}
                    Ok(count) => page.note(super::language(cx).fill(dry_core::ui::word::CHAT_UPLOADED, &[("count", &count.to_string())]), cx),
                    Err(problem) => page.note(problem, cx),
                }
                page.look(cx);
            });
        })
        .detach();
    }
}

/// What the preview shows now: the agent may have opened another page of it.
#[cfg(target_family = "wasm")]
async fn see_preview(page: &gpui::WeakEntity<Page>, cx: &mut gpui::AsyncApp) {
    let Ok((Stands::Runs(id), folder)) = page.update(cx, |page, _| (page.stands.clone(), page.folder())) else { return };
    let Some(shown) = crate::host::preview::shown(&id, &folder).await else { return };
    let _ = page.update(cx, |page, cx| {
        let Some(project) = page.project_mut().filter(|project| project.folder == folder) else { return };
        // (A page of it asked for a moment ago is not known there yet.)
        let port = shown.port.or(project.preview.port);
        let now = Preview { port, path: shown.path, errors: shown.errors, link: shown.link };
        if project.preview != now {
            project.preview = now;
            cx.notify();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, is_folder: bool) -> Entry {
        Entry { path: path.into(), is_folder, size: 1 }
    }

    fn project() -> Project {
        Project::of(&chat::Folder { home: "/home/user".into(), path: "dev/ada".into(), ..chat::Folder::default() })
    }

    #[test]
    fn what_is_in_a_folder_stands_right_under_it_and_only_while_it_is_unfolded() {
        let mut one = project();
        one.entries = vec![entry("src", true), entry("app.py", false), entry("src/web", true), entry("src/a.py", false), entry("src/web/x.js", false)];
        let paths = |one: &Project| one.tree().iter().map(|entry| entry.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&one), ["src", "app.py"]);
        one.expanded.extend(["src".to_string(), "src/web".to_string()]);
        assert_eq!(paths(&one), ["src", "src/web", "src/web/x.js", "src/a.py", "app.py"]);
        assert_eq!(one.listed(), ["src", "src/web"]);
        one.expanded.remove("src");
        assert_eq!(one.listed(), Vec::<String>::new(), "what is in a folded folder is not asked for");
    }

    #[test]
    fn a_file_the_agent_opens_is_listed_and_goes_when_it_closes_it() {
        let mut one = project();
        one.open.push(Open { path: "mine.py".into(), editor: None, is_agents: false, is_persons: true });
        one.agent_has(&["app.py".into()]);
        let paths = |one: &Project| one.open.iter().map(|open| (open.path.clone(), open.is_agents)).collect::<Vec<_>>();
        assert_eq!(paths(&one), [("mine.py".to_string(), false), ("app.py".to_string(), true)]);
        one.agent_has(&["mine.py".into()]);
        assert_eq!(paths(&one), [("mine.py".to_string(), true)]);
        one.agent_has(&[]);
        assert_eq!(paths(&one), [("mine.py".to_string(), false)], "the person's own stays");
    }

    #[test]
    fn a_port_is_new_once_and_again_after_it_was_gone() {
        let mut one = project();
        assert_eq!(one.goes_on(Vec::new(), vec![8000]), Some(8000));
        assert_eq!(one.goes_on(Vec::new(), vec![8000]), None);
        one.offered = Some(8000);
        assert_eq!(one.goes_on(Vec::new(), vec![]), None);
        assert_eq!(one.offered, None, "what answers no more is not offered");
        assert_eq!(one.goes_on(Vec::new(), vec![5173, 8000]), Some(5173));
    }

    #[test]
    fn what_goes_on_is_read_as_the_machines_page_writes_it() {
        let run: Run = serde_json::from_value(json!({ "name": "web", "command": "python3 app.py", "folder": "/home/user", "state": "running", "code": null, "ports": [8000], "seconds": 3, "last": ["ready"] })).unwrap();
        assert_eq!((run.ports, run.code, run.last), (vec![8000], None, vec!["ready".to_string()]));
    }
}
