//! folder.rs: an agent's own folder in the machine it works in (`machine.rs`), which the person sees too.
//! Two artifacts work in it: `files` shows what is there and holds files open, `terminal` runs commands.
//!
//! ```text
//! files.open(app.py) ─► one look: is it there? a file, or a folder? ─► kept in `opened`
//! before each prompt  ─► one look (Work::Look) ─► Looks, beside the desk
//! # Open           ◄─ the last look: the entries, then each open file's text
//! ```
//!
//! What is opened is taken from what is free in the prompt, and refused where it does not fit; a file that
//! was written and has no room there is not open, and its line says so.
//!
//! What is open is kept nowhere: it is read back from the history's `files.…` lines. What the person
//! opens in the page's list is such a line too (`open_for`). The last look is kept while the app runs,
//! so a page shows the folder without starting the machine.
//!
//! The machine takes a while to start, and most chats never need it. So no look starts one: a command, a
//! server and its page do, and a file that is on its disk alone. A file written before that waits for
//! it (the app keeps it), and is shown as any other. A folder is looked at before a prompt only when it
//! is worked in: from the start for an agent whose file says `folder: …`, and for any other once one of
//! these tools was called in its chat.

use std::any::Any;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use engine::element::{goal, skills};
use engine::format::block;
use engine::inference::Asked;
use engine::command::is_named;
use engine::tool::{Artifact, Call, Called, Does, Live, Made, Part, Tool};
use engine::{EngineSpec, Error, Free, Message, ReactEngine, Role, Said, Store, Toolbox};
use serde::Deserialize;

use crate::desk::{Desk, Wish, Work, as_file, parts, parts_but, unquoted};
use crate::machine::{Known, Machine, Machines, inside};
use crate::team::as_it_works;
use crate::{Entry, Folder, agents, canvas, preview};

/// The folders of one name that are looked at before the person is asked for one.
const MOST_FOLDERS: usize = 50;
/// The most characters of open files one prompt holds.
const MOST_OPEN: usize = 60_000;

/// What the machine answers to `Work::Look`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Look {
    /// The folder's own entries, then those of each folder asked for; 300 at the most.
    #[serde(default)]
    pub tree: Vec<Seen>,
    /// The files asked for.
    #[serde(default)]
    pub files: Vec<Text>,
    /// The machine does not run: this is how the folder was when it last did, with what was written
    /// since. A file it cannot give now is left out of `files`.
    #[serde(default)]
    pub asleep: bool,
    /// The same, and something was done in the folder: there may be more in it than is known.
    #[serde(default)]
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Seen {
    pub path: String,
    #[serde(default)]
    pub dir: bool,
    #[serde(default)]
    pub size: u64,
}

/// A file's text, or why there is none.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Text {
    pub path: String,
    #[serde(default)]
    pub text: String,
    /// The file is longer than the text given.
    #[serde(default)]
    pub cut: bool,
    #[serde(default)]
    pub problem: Option<String>,
}

/// A command that goes on by itself.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Run {
    pub name: String,
    pub command: String,
    pub folder: String,
    /// running, suspended or ended.
    pub state: String,
    #[serde(default)]
    pub code: Option<i32>,
    /// The ports it answers on.
    #[serde(default)]
    pub ports: Vec<u16>,
    /// The last lines it wrote.
    #[serde(default)]
    pub last: Vec<String>,
}

/// What the machine answers to `Work::Runs`: those of the folder, and no other's.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Runs {
    #[serde(default)]
    pub runs: Vec<Run>,
    /// The port that is this folder's own; none while no machine gave it one.
    #[serde(default)]
    pub port: Option<u16>,
}

/// How each folder was at the last look, and why a later one failed.
pub(crate) type Looks = Arc<Mutex<BTreeMap<(Machine, String), (Look, Option<String>)>>>;

/// One agent's folder, as its engine works in it.
#[derive(Clone)]
struct Place {
    desk: Desk,
    agent: String,
    home: Home,
    /// What is open, the last opened last, and the folder it is in: in another, nothing is.
    opened: Arc<Mutex<(String, Vec<Open>)>>,
    /// Every file it has read or written, open or not: only those does it write over.
    known: Arc<Mutex<BTreeSet<String>>>,
    /// The text of each as this engine read or wrote it last: where others work in the folder too, it may be another now.
    read: Arc<Mutex<BTreeMap<String, String>>>,
    room: Arc<Mutex<InPrompt>>,
}

/// What the prompt has room for: what an opened file is taken from, and the most the open ones may have
/// in the next one.
#[derive(Clone, Default)]
struct InPrompt {
    free: Free,
    most: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
struct Open {
    path: String,
    is_folder: bool,
    /// Its first and last line, where only a part of it is open.
    lines: Option<(usize, usize)>,
    /// Its text as it was when it was opened, where this engine opened it.
    was: Option<String>,
}

/// The artifacts, each made for the agent whose folder it is in.
pub fn made(desk: &Desk) -> Vec<Made> {
    let (files, terminal, preview) = (desk.clone(), desk.clone(), desk.clone());
    vec![
        Made { name: "files".into(), make: Arc::new(move |spec| Place::of(&files, spec).files().into()) },
        Made { name: "terminal".into(), make: Arc::new(move |spec| Place::of(&terminal, spec).terminal().into()) },
        Made { name: "preview".into(), make: Arc::new(move |spec| preview::artifact(&Home::of(&preview, spec)).into()) },
    ]
}

/// The person opens a file or a folder for an agent, in the page's list: the same as the agent's own
/// `files.open`, and kept as it is, in the history. An agent that works has it in its next prompt.
pub fn open_for(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str, path: &str, is_folder: bool) -> Result<(), Error> {
    let opened = if is_folder { FOLDER_OPENED } else { "opened" };
    keep_for(files, toolbox, agent, "files.open", path, |path| format!("{opened} {path}, by the person"))
}

impl Open {
    /// What of the file's text stands in the prompt.
    fn seen<'a>(&self, text: &'a str) -> Cow<'a, str> {
        match self.lines {
            Some((first, last)) => Cow::Owned(text.lines().skip(first - 1).take(last + 1 - first).collect::<Vec<_>>().join("\n")),
            None => Cow::Borrowed(text),
        }
    }
}

/// `120-200`: the first and the last line of a part.
fn lines_of(written: &str) -> Result<Option<(usize, usize)>, String> {
    let written = written.trim().trim_start_matches("lines").trim();
    if written.is_empty() {
        return Ok(None);
    }
    let (first, last) = written.split_once(['-', '–']).unwrap_or((written, written));
    match (first.trim().parse::<usize>(), last.trim().parse::<usize>()) {
        (Ok(first), Ok(last)) if first > 0 && first <= last => Ok(Some((first, last))),
        _ => Err(format!("{written} are no lines: files.open(app.py, 120-200)")),
    }
}

/// The person closes one: the same as the agent's own `skills.close`.
pub fn close_for(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str, path: &str) -> Result<(), Error> {
    keep_for(files, toolbox, agent, "skills.close", path, |path| format!("closed {path}; the person did"))
}

fn keep_for(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str, call: &str, path: &str, came: impl Fn(&str) -> String) -> Result<(), Error> {
    let engine = crate::engine(files, toolbox, agent, crate::inference(&crate::Settings::default()))?;
    let place = place_of(&engine).ok_or_else(|| Error::file(agent, "this agent has no files"))?;
    let path = place.file(path).map_err(|problem| Error::file(agent, problem))?;
    let called = Called::new(call, &path, Ok(came(&path)));
    files.append(agent, &[Message::now(Role::Tool, called.write())])
}

/// What a page shows of an engine's folder; none for an engine without `files`.
pub fn shown(engine: &ReactEngine) -> Option<Folder> {
    let place = place_of(engine)?;
    let (machine, home, problem) = match place.home.site() {
        Ok(site) => (site.machine, site.known.home, None),
        Err(problem) => (Machine::default(), String::new(), Some(problem)),
    };
    Some(Folder { machine, home, problem, path: place.home.name(), entries: place.entries(&place.last().0), runs: place.runs().runs })
}

fn place_of(engine: &ReactEngine) -> Option<&Place> {
    let files = engine.tools.parts.iter().find_map(|part| match part {
        Part::Artifact(artifact) if artifact.name == "files" => artifact.context.as_deref(),
        _ => None,
    })?;
    // From "anything that says something of itself" back to the one kind made here.
    (files as &dyn Any).downcast_ref::<Place>()
}

/// The machine of one agent, and what is known of it.
#[derive(Clone)]
struct Site {
    machine: Machine,
    known: Known,
}

/// Where an agent works, from its machine's home folder. A new agent's folder may hold what a deleted one of its
/// name left there: then it takes the next that is free, `dev/ada-2`, and its file says so. That is
/// looked at when it first needs the machine; until then this is the folder it would have.
#[derive(Clone)]
pub(crate) struct Home {
    desk: Desk,
    agent: String,
    /// Or why it can work nowhere. It stays the same as long as the engine, unless the agent itself goes
    /// to another (`env.rs`): a machine chosen meanwhile is the next engine's.
    site: Arc<Mutex<Result<Site, String>>>,
    name: Arc<Mutex<String>>,
    is_new: Arc<AtomicBool>,
    /// How often agents had moved when this was last read (`Desk::moves`).
    moves: Arc<AtomicUsize>,
}

impl Home {
    pub fn of(desk: &Desk, spec: &EngineSpec) -> Self {
        let (site, name) = Home::said_by(desk, spec);
        let moves = Arc::new(AtomicUsize::new(desk.moves()));
        Home { desk: desk.clone(), agent: spec.name.clone(), site: Arc::new(Mutex::new(site)), name: Arc::new(Mutex::new(name)), is_new: Arc::new(AtomicBool::new(spec.new_folder)), moves }
    }

    fn said_by(desk: &Desk, spec: &EngineSpec) -> (Result<Site, String>, String) {
        match site_of(&desk.machines(), spec) {
            Ok((site, name)) => (Ok(site), name),
            Err(problem) => (Err(problem), name_of(spec)),
        }
    }

    /// An agent went to another place since this was read: its file says whether it is this one.
    fn follow(&self) {
        let moves = self.desk.moves();
        if self.moves.swap(moves, Ordering::Relaxed) == moves {
            return;
        }
        let Some(spec) = self.desk.files().and_then(|files| as_it_works(&files, &self.agent, &mut Vec::new()).ok()) else { return };
        (*self.site.lock().unwrap(), *self.name.lock().unwrap()) = Home::said_by(&self.desk, &spec);
        self.is_new.store(spec.new_folder, Ordering::Relaxed);
    }

    /// Why it can work nowhere: its file names a place that is not here. Only the person mends that.
    pub fn refused(&self) -> Result<(), String> {
        self.site().map(|_| ())
    }

    fn site(&self) -> Result<Site, String> {
        self.follow();
        self.site.lock().unwrap().clone()
    }

    /// The same, asking another desk.
    #[cfg(test)]
    pub fn behind(&self, desk: &Desk) -> Home {
        Home { desk: desk.clone(), ..self.clone() }
    }

    /// Nobody has looked yet whether it is free. Another tool of the agent, or the page, may have
    /// settled it meanwhile: the agent's file says so.
    pub fn is_new(&self) -> bool {
        self.follow();
        if self.is_new.load(Ordering::Relaxed)
            && let Some(files) = self.desk.files()
            && let Ok(spec) = as_it_works(&files, &self.agent, &mut Vec::new())
            && !spec.new_folder
        {
            let named = self.site().ok().and_then(|site| name_in(&spec, &site.known).ok());
            *self.name.lock().unwrap() = named.unwrap_or_else(|| name_of(&spec));
            self.is_new.store(false, Ordering::Relaxed);
        }
        self.is_new.load(Ordering::Relaxed)
    }

    pub fn name(&self) -> String {
        self.is_new();
        self.name.lock().unwrap().clone()
    }

    /// The same, whole: `/home/user/dev/builder`.
    pub fn folder(&self) -> String {
        let site = self.site();
        let home = site.as_ref().map_or("", |site| site.known.home.trim_end_matches('/'));
        format!("{home}/{}", self.name())
    }

    /// Two agents in two machines may each have a `dev/ada`: what is known of one is not of the other.
    fn key(&self) -> (Machine, String) {
        (self.site().map(|site| site.machine).unwrap_or_default(), self.name())
    }

    pub fn machine(&self) -> Machine {
        self.key().0
    }

    /// Asks the machine this agent works in, or says why there is none.
    pub fn ask(&self, work: Work) -> Asked<'static, Result<Said, String>> {
        match self.site() {
            Ok(site) => self.desk.ask(Wish::Work(site.machine, work)),
            Err(problem) => failed(problem),
        }
    }

    async fn holds_files(&self, name: &str) -> Result<bool, String> {
        let home = self.site()?.known.home;
        let look = Work::Look { folder: format!("{}/{name}", home.trim_end_matches('/')), expanded: Vec::new(), open: Vec::new(), needs: Some(String::new()) };
        let came = self.ask(look).await?;
        let look: Look = serde_json::from_str(&came.words).map_err(|problem| format!("what the machine said of {name} could not be read: {problem}"))?;
        Ok(!look.tree.is_empty() || look.used)
    }

    /// Before the machine is used for this agent: from here on its folder stays the same.
    pub async fn settle(&self) -> Result<(), String> {
        let Some(files) = self.desk.files().filter(|_| self.is_new()) else { return Ok(()) };
        let (machine, own) = (self.site()?.machine, self.name());
        let machines = self.desk.machines();
        let is_at = |spec: &EngineSpec, folder: &String| site_of(&machines, spec).is_ok_and(|(site, name)| site.machine == machine && name == *folder);
        let every: Vec<EngineSpec> = agents::agents(&files).iter().filter_map(|name| agents::agent(&files, name).ok()).collect();
        // One on a team works in its maker's: that one is new.
        let Some(owner) = every.iter().find(|spec| spec.new_folder && is_at(spec, &own)).map(|spec| spec.name.clone()) else { return Ok(()) };
        let is_others = |folder: &String| every.iter().any(|spec| spec.name != owner && spec.maker().is_none() && is_at(spec, folder));
        for number in 1..=MOST_FOLDERS {
            let folder = if number == 1 { own.clone() } else { format!("{own}-{number}") };
            if is_others(&folder) || self.holds_files(&folder).await? {
                continue;
            }
            // While the machine was asked, another may have settled it, and written there since.
            if self.is_new() {
                agents::settled(&files, &owner, (number > 1).then_some(&folder)).map_err(|problem| problem.to_string())?;
            }
            return Ok(());
        }
        Err(format!("{own} has files already, and so has every folder up to {own}-{MOST_FOLDERS}: the person can give {owner} a folder on the Agents page"))
    }
}

/// Settles an agent's folder now, for a page that knows the machine to run.
pub async fn settle(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str) -> Result<(), Error> {
    let engine = crate::engine(files, toolbox, agent, crate::inference(&crate::Settings::default()))?;
    let home = homes(&engine).next();
    match home {
        Some(home) => home.settle().await.map_err(Error::Machine),
        None => Ok(()),
    }
}

/// The person starts the machine for an agent, also for one that never worked there: its folder is
/// settled, and looked at.
pub async fn start(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str) -> Result<(), Error> {
    let engine = crate::engine(files, toolbox, agent, crate::inference(&crate::Settings::default()))?;
    let home = homes(&engine).next();
    let Some(home) = home else { return Ok(()) };
    home.ask(Work::Wake { folder: home.folder() }).await.map_err(Error::Machine)?;
    home.settle().await.map_err(Error::Machine)?;
    home.holds_files(&home.name()).await.map(|_| ()).map_err(Error::Machine)
}

/// What an engine works in the machine with knows where its agents are kept.
pub(crate) fn knows(engine: &ReactEngine, files: &Arc<dyn Store>) {
    homes(engine).for_each(|home| *home.desk.files.lock().unwrap() = Some(files.clone()));
}

fn homes(engine: &ReactEngine) -> impl Iterator<Item = Home> {
    let contexts = engine.tools.parts.iter().filter_map(|part| match part {
        Part::Artifact(artifact) => artifact.context.as_deref(),
        _ => None,
    });
    contexts.filter_map(|context| {
        let context = context as &dyn Any;
        let place = context.downcast_ref::<Place>().or_else(|| context.downcast_ref::<Ready>().map(|ready| &ready.0));
        place.map(|place| place.home.clone()).or_else(|| canvas::home(context))
    })
}

/// The machine an agent works in, and its folder from the home folder there.
fn site_of(machines: &Machines, spec: &EngineSpec) -> Result<(Site, String), String> {
    let machine = machines.of(spec)?;
    let known = machines.known(machine).clone()?;
    let name = name_in(spec, &known)?;
    Ok((Site { machine, known }, name))
}

/// An agent's folder: the one its file names, as it is written there, else one of its own.
pub fn name_of(spec: &EngineSpec) -> String {
    let given = spec.folder.as_deref().unwrap_or_default().trim();
    if given.is_empty() { own_name(&spec.name) } else { given.to_string() }
}

/// The same from a machine's home folder. A whole path may name it too, when it is in there.
fn name_in(spec: &EngineSpec, known: &Known) -> Result<String, String> {
    let given = name_of(spec);
    let whole = given.strip_prefix('~').map_or(given.clone(), |rest| format!("{}{rest}", known.tilde));
    let name = match whole.starts_with('/') {
        true => inside(&whole, &known.home).ok_or_else(|| format!("folder: {given} is not in {}, where the agents' folders are", known.home))?,
        false => whole.trim_matches('/'),
    };
    if name.split('/').any(|step| step == ".." || step == ".") {
        return Err(format!("folder: {given} is not a plain path: write it without . and .."));
    }
    Ok(if name.is_empty() { own_name(&spec.name) } else { name.to_string() })
}

/// The folder of an agent whose file names none.
pub(crate) fn own_name(agent: &str) -> String {
    format!("dev/{agent}")
}

/// Whether an agent made this one with `env.create`: `env/ada/two`.
pub(crate) fn is_made(agent: &str, folder: &str) -> bool {
    folder.strip_prefix("env/").and_then(|rest| rest.strip_prefix(agent)).is_some_and(|rest| rest.starts_with('/'))
}

/// Whether this is the folder an agent has when nobody chose one: `dev/ada`, or `dev/ada-2`.
pub(crate) fn is_own(agent: &str, folder: &str) -> bool {
    let Some(rest) = folder.strip_prefix(&own_name(agent)) else { return false };
    rest.is_empty() || rest.strip_prefix('-').is_some_and(|number| number.parse::<usize>().is_ok())
}

impl Look {
    /// What is kept once this was seen: of a machine that does not run, a file it cannot give now is as
    /// it was when it last could.
    fn after(&self, before: &Look) -> Look {
        let mut now = self.clone();
        if self.asleep {
            let is_new = |file: &&Text| !self.files.iter().any(|now| now.path == file.path);
            now.files.extend(before.files.iter().filter(is_new).cloned());
        }
        now
    }
}

impl Place {
    fn of(desk: &Desk, spec: &EngineSpec) -> Self {
        let place = Place { desk: desk.clone(), agent: spec.name.clone(), home: Home::of(desk, spec), opened: Arc::default(), known: Arc::default(), read: Arc::default(), room: Arc::default() };
        if spec.folder.is_some() {
            place.use_it();
        }
        place
    }

    /// From now on it is looked at before every prompt.
    fn use_it(&self) {
        self.desk.in_use.lock().unwrap().insert(self.home.key());
    }

    fn is_in_use(&self) -> bool {
        // What is known of a folder of its name is of another's work.
        !self.home.is_new() && self.desk.in_use.lock().unwrap().contains(&self.home.key())
    }

    /// The commands started in this folder, as the machine last said.
    fn runs(&self) -> Runs {
        self.desk.runs.lock().unwrap().get(&self.home.key()).cloned().unwrap_or_default()
    }

    /// Asks the machine for the commands started in it.
    fn look_at_runs(&self) -> Asked<'static, Result<(), String>> {
        let (asked, runs, key) = (self.home.ask(Work::Runs { folder: self.folder() }), self.desk.runs.clone(), self.home.key());
        Box::pin(async move {
            let answer: Runs = serde_json::from_str(&asked.await?.words).map_err(|problem| format!("what the machine said of its commands could not be read: {problem}"))?;
            runs.lock().unwrap().insert(key, answer);
            Ok(())
        })
    }

    fn folder(&self) -> String {
        self.home.folder()
    }

    fn last(&self) -> (Look, Option<String>) {
        if self.home.is_new() {
            return Default::default();
        }
        self.desk.looks.lock().unwrap().get(&self.home.key()).cloned().unwrap_or_default()
    }

    fn opened(&self) -> Vec<Open> {
        self.in_this_folder().1.clone()
    }

    fn in_this_folder(&self) -> MutexGuard<'_, (String, Vec<Open>)> {
        let folder = self.folder();
        let mut opened = self.opened.lock().unwrap();
        if opened.0 != folder {
            *opened = (folder, Vec::new());
        }
        opened
    }

    /// One opened again is the last opened.
    fn open(&self, path: &str, is_folder: bool, lines: Option<(usize, usize)>) {
        self.close(path);
        self.known.lock().unwrap().insert(path.to_string());
        self.in_this_folder().1.push(Open { path: path.to_string(), is_folder, lines, was: None });
    }

    /// Room for a file of so many characters, in place of what it takes now. When there is not, it stays
    /// as it was, open or not.
    fn take(&self, path: &str, characters: usize) -> Result<(), String> {
        let now = self.shown().get(path).copied().unwrap_or(0);
        let free = self.room.lock().unwrap().free.clone();
        free.give(now);
        free.take(path, characters).inspect_err(|_| free.spend(now))
    }

    /// The open files whose text stands in the prompt, each with its characters.
    fn shown(&self) -> BTreeMap<String, usize> {
        fitting(&self.opened(), &self.last().0.files, self.room.lock().unwrap().most)
    }

    fn close(&self, path: &str) {
        self.in_this_folder().1.retain(|open| open.path != path);
    }

    /// Looks at the folder, with `also` as if it were open, and keeps what was seen. Only for `also` is a
    /// machine started, when it alone has the file.
    fn look(&self, also: Option<&str>) -> Asked<'static, Result<Look, String>> {
        let opened = self.opened();
        let folders = opened.iter().filter(|open| open.is_folder).map(|open| open.path.clone());
        let holding = opened.iter().map(|open| open.path.as_str()).chain(also).flat_map(folders_above);
        let expanded: BTreeSet<String> = folders.chain(holding).collect();
        let mut open: Vec<String> = opened.iter().filter(|open| !open.is_folder).map(|open| open.path.clone()).collect();
        open.extend(also.filter(|also| !opened.iter().any(|open| open.path == *also)).map(str::to_string));
        let asked = self.home.ask(Work::Look { folder: self.folder(), expanded: expanded.into_iter().collect(), open, needs: also.map(str::to_string) });
        let place = self.clone();
        Box::pin(async move {
            let read = |said: Said| serde_json::from_str::<Look>(&said.words).map_err(|problem| format!("what the machine said of it could not be read: {problem}"));
            let came = asked.await.and_then(read);
            let key = place.home.key();
            let mut looks = place.desk.looks.lock().unwrap();
            let kept = looks.entry(key).or_default();
            match &came {
                Ok(look) => *kept = (look.after(&kept.0), None),
                Err(problem) => kept.1 = Some(problem.clone()),
            }
            came
        })
    }

    /// A path as the folder names it: `./a`, `~/dev/builder/a` and `/home/user/dev/builder/a` are `a`.
    /// The folder itself is empty.
    fn path(&self, written: &str) -> Result<String, String> {
        let written = unquoted(written).trim();
        let tilde = self.home.site().map_or(String::new(), |site| site.known.tilde);
        let whole = written.strip_prefix('~').map_or(written.to_string(), |rest| format!("{tilde}{rest}"));
        let inside = match whole.strip_prefix(&self.folder()).filter(|rest| rest.is_empty() || rest.starts_with('/')) {
            Some(rest) => rest,
            None if whole.starts_with('/') => return Err(format!("{written} is not in your folder {}", self.folder())),
            None => &whole,
        };
        let mut steps: Vec<&str> = Vec::new();
        for step in inside.split('/').filter(|step| !step.is_empty() && *step != ".") {
            match step {
                ".." => drop(steps.pop().ok_or_else(|| format!("{written} is not in your folder {}", self.folder()))?),
                step => steps.push(step),
            }
        }
        Ok(steps.join("/"))
    }

    fn file(&self, written: &str) -> Result<String, String> {
        let path = self.path(written)?;
        // `path` is what the tools call it: a file's name was meant, and left out.
        if path.is_empty() || path == "path" || path.contains('\n') { Err("first give the file's path, then a comma: app.py, …".to_string()) } else { Ok(path) }
    }

    fn entries(&self, look: &Look) -> Vec<Entry> {
        let opened = self.opened();
        let is_open = |path: &str| opened.iter().any(|open| open.path == path);
        look.tree.iter().map(|seen| Entry { path: seen.path.clone(), is_folder: seen.dir, size: seen.size, is_open: is_open(&seen.path) }).collect()
    }

    // ── The tools ──────────────────────────────────────────────────────

    fn files(&self) -> Artifact {
        let parts = vec![
            self.tool("open", &["path", "lines?"], "Opens a file: its text is in # Open from your next answer on, always as the file is then. Of a long one, a part: files.open(app.py, 120-200). Of a folder, lists what is in it.", |place, input| place.opens(input)).that(Does::Looks),
            self.tool("write", &["path", "text"], "Writes a whole file, with the folders it needs, and opens it: files.write(app.py, the text as a block).", |place, input| place.writes(input)),
            self.tool("edit", &["path", "old?", "new"], "Changes one place in a file: old is text that the file holds once, to the letter; new goes in its place: files.edit(app.py, a block, a block). With no old, files.edit(app.py, , a block), new is added at the end: so a long file is written, a part in each answer.", |place, input| place.edits(input)),
        ];
        Artifact { name: "files".into(), description: self.about_files(), parts, context: Some(Arc::new(self.clone())) }
    }

    /// Of the machine it works in now.
    fn about_files(&self) -> String {
        let whose = match self.home.machine() {
            Machine::Sandbox => "Your folder in a Linux machine: what is in it, and the text of the files you open. A path is from this folder. Nothing there reaches the person's computer, so nobody is asked first.",
            Machine::Computer => "Your folder on the person's own computer: what is in it, and the text of the files you open. A path is from this folder, and nothing outside it can be opened or written, nor what a link leads to. In it nobody is asked first.",
        };
        self.home.site().map_or_else(|problem| format!("There is no folder to work in: {problem}"), |_| whose.to_string())
    }

    fn terminal(&self) -> Artifact {
        let run = self.tool("run", &["command"], "Runs a command in your folder and gives what it wrote and its exit code: [exit 0] is success, and [stopped: …] that its time ran out. One of several lines, or with quotes, goes in a block. Each starts anew in your folder, cannot be typed into, and is stopped after ten minutes.", |place, input| {
            let command = input.trim();
            // Quotes round the whole are the model's; quotes inside are the command's.
            let command = Some(unquoted(command)).filter(|inside| !inside.contains('"')).unwrap_or(command);
            if command.is_empty() {
                return failed("give the command to run: run(ls -l)".to_string());
            }
            place.home.ask(Work::Run { folder: place.folder(), command: command.to_string(), by: place.agent.clone() })
        });
        let named = |name: &str, description: &str, work: fn(&Place, &str) -> Asked<'static, Result<Said, String>>| self.tool(name, &["name"], description, work);
        let parts = vec![
            run,
            self.tool("start", &["name", "command"], "Starts a command that goes on by itself, such as a server, under a name you give it: terminal.start(web, python3 -m http.server $PORT --bind 127.0.0.1). Let a server listen on $PORT: that port is your folder's own, and so is the name. It runs until you stop it, and # Open shows how it is.", |place, input| match parts(input, "start(web, python3 app.py)") {
                Ok([name, command]) => place.home.ask(Work::Start { folder: place.folder(), name: name.text, command: command.lines().trim().to_string(), by: place.agent.clone() }),
                Err(why) => failed(why),
            }),
            named("output", "The last hundred lines that one wrote.", |place, name| place.of_run(name, |folder, name| Work::Output { folder, name })).that(Does::Tidies),
            named("suspend", "Holds one where it is; resume lets it go on.", |place, name| place.of_run(name, |folder, name| Work::Suspend { folder, name })),
            named("resume", "Lets a suspended one go on.", |place, name| place.of_run(name, |folder, name| Work::Resume { folder, name })),
            named("stop", "Ends one. To start it anew after a change: stop it, then start it.", |place, name| place.of_run(name, |folder, name| Work::Stop { folder, name })),
        ];
        Artifact { name: "terminal".into(), description: self.about_commands(), parts, context: Some(Arc::new(Ready(self.clone()))) }
    }

    fn about_commands(&self) -> String {
        match self.home.site() {
            Ok(site) => format!("Runs commands {}", site.known.has),
            Err(problem) => format!("There is no machine to run a command in: {problem}"),
        }
    }

    fn tool(&self, name: &str, args: &[&str], description: &str, work: fn(&Place, &str) -> Asked<'static, Result<Said, String>>) -> Part {
        let place = self.clone();
        let call: Call = Arc::new(move |input| {
            if !place.home.is_new() {
                place.use_it();
                return work(&place, input);
            }
            let (place, input) = (place.clone(), input.to_string());
            Box::pin(async move {
                let before = place.home.name();
                place.home.settle().await?;
                place.use_it();
                // The prompt named the folder it would have had.
                if place.home.name() != before && input.contains(&before) {
                    return Err(format!("nothing was done: {before} has files of another, so your folder is {}. Write it again, for that one", place.folder()));
                }
                work(&place, &input).await
            })
        });
        Part::Tool(Tool::new(name, description, args, call))
    }

    fn of_run(&self, name: &str, work: fn(String, String) -> Work) -> Asked<'static, Result<Said, String>> {
        match unquoted(name).trim() {
            "" => failed("give the name it was started with; # Open lists them".to_string()),
            name => self.home.ask(work(self.folder(), name.to_string())),
        }
    }

    fn opens(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let (path, lines) = match self.path_and_lines(input) {
            Ok((path, _)) if path.is_empty() => return Box::pin(async { Ok(Said::from("your folder is always shown".to_string())) }),
            Ok(read) => read,
            Err(why) => return failed(why),
        };
        let (place, looked) = (self.clone(), self.look(Some(&path)));
        Box::pin(async move {
            let look = looked.await?;
            let Some(seen) = look.tree.iter().find(|seen| seen.path == path) else {
                let there: Vec<&str> = look.tree.iter().map(|seen| seen.path.as_str()).collect();
                let there = if there.is_empty() { "nothing".to_string() } else { there.join(", ") };
                return Err(format!("{path} is not there. Your folder has: {there}"));
            };
            let file = look.files.iter().find(|file| file.path == path);
            let text = file.map(|file| file.text.clone());
            if let (Some(file), Some((first, last))) = (file.filter(|file| file.cut), lines)
                && last > file.text.lines().count()
            {
                return Err(format!("only its first {} lines are read here. A command shows the others: sed -n '{first},{last}p' {path}", file.text.lines().count()));
            }
            let opened = Open { path: path.clone(), is_folder: seen.dir, lines, was: None };
            let characters = text.as_ref().filter(|_| lines.is_some()).map_or(usize::try_from(seen.size).unwrap_or(usize::MAX), |text| opened.seen(text).chars().count());
            if let Some(Err(why)) = (!seen.dir).then(|| place.take(&path, characters)) {
                // (One that cannot be read has no parts to tell of.)
                let text = text.filter(|text| lines.is_none() && !text.is_empty()).ok_or_else(|| why.clone())?;
                return Ok(Said::from(format!("{path}{NOT_OPEN}{why}.\n{}", outline(&path, &text))));
            }
            let was = place.opened().into_iter().find(|open| open.path == path).and_then(|open| open.was);
            place.open(&path, seen.dir, lines);
            if seen.dir {
                return Ok(Said::from(format!("{FOLDER_OPENED} {path}")));
            }
            let is_other = was.is_some() && was != text;
            place.in_this_folder().1.last_mut().into_iter().for_each(|open| open.was = text.clone());
            text.iter().for_each(|text| drop(place.read.lock().unwrap().insert(path.clone(), text.clone())));
            let which = lines.map_or(path.clone(), |(first, last)| format!("{path}, lines {first} to {last}"));
            Ok(Said::from(format!("opened {which}: its text{} is in # Open", if is_other { ", changed since you opened it before," } else { "" })))
        })
    }

    /// What `files.open` is given: a path, and perhaps which of its lines.
    fn path_and_lines(&self, input: &str) -> Result<(String, Option<(usize, usize)>), String> {
        // (A path may have a comma of its own.)
        match block::unwrapped(input).rsplit_once(',') {
            Some((path, lines)) if lines.trim().starts_with(|first: char| first.is_ascii_digit()) || lines.trim().starts_with("lines") => Ok((self.path(path)?, lines_of(lines)?)),
            _ => Ok((self.path(input)?, None)),
        }
    }

    fn writes(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let read = parts(input, "write(app.py, the text as a block)").and_then(|[path, text]| Ok((self.file(&path.text)?, as_file(&text))));
        let (path, text) = match read {
            Ok(read) => read,
            Err(why) => return failed(why),
        };
        if self.is_unread(&path) {
            return self.opens_unread(path);
        }
        if self.has_others() { self.written_where_it_is_the_same(path, text) } else { self.written(path, text) }
    }

    /// Whether somebody else may write in this folder at the same time: so it is with who leads a part of a mission.
    fn has_others(&self) -> bool {
        self.agent.contains('.') && crate::desk::main_of(&self.folder()) == self.folder()
    }

    /// Writes the file whole, but over nothing that another put there since it was read.
    fn written_where_it_is_the_same(&self, path: String, text: String) -> Asked<'static, Result<Said, String>> {
        let place = self.clone();
        let look = Work::Look { folder: self.folder(), expanded: folders_above(&path), open: vec![path.clone()], needs: Some(path.clone()) };
        Box::pin(async move {
            let look = place.home.ask(look).await.ok().and_then(|said| serde_json::from_str::<Look>(&said.words).ok());
            let now = look.and_then(|look| look.files.into_iter().find(|file| file.path == path)).map_or(String::new(), |file| file.text);
            let is_other = !now.is_empty() && place.read.lock().unwrap().get(&path) != Some(&now);
            if !is_other {
                return place.written(path, text).await;
            }
            let opened = place.opens(&path).await.map_or_else(|why| why, |said| said.words);
            place.read.lock().unwrap().insert(path.clone(), now);
            Err(format!("nothing was written: another has changed {path} since you read it. Now {opened}. Change your part of it with files.edit, or write it whole once more, with theirs in it"))
        })
    }

    /// Whether there is something in this file that the agent has never seen.
    fn is_unread(&self, path: &str) -> bool {
        let is_there = self.is_in_use() && self.last().0.tree.iter().any(|seen| seen.path == path && !seen.dir && seen.size > 0);
        is_there && !self.known.lock().unwrap().contains(path)
    }

    /// In place of writing over it, shows what is in it. Asked for once more, it is written.
    fn opens_unread(&self, path: String) -> Asked<'static, Result<Said, String>> {
        self.known.lock().unwrap().insert(path.clone());
        let opened = self.opens(&path);
        Box::pin(async move {
            let said = opened.await.map_or_else(|why| why, |said| said.words);
            Err(format!("nothing was written: {path} is there already, and you had not read it. Now {said}. Change it with files.edit, or write it whole once more"))
        })
    }

    /// Writes a file and opens it, where the prompt has room for it.
    fn written(&self, path: String, text: String) -> Asked<'static, Result<Said, String>> {
        let (place, characters) = (self.clone(), text.chars().count());
        let read = text.clone();
        let asked = self.home.ask(Work::Write { folder: self.folder(), path: path.clone(), text });
        Box::pin(async move {
            let mut said = asked.await?;
            place.read.lock().unwrap().insert(path.clone(), read);
            match place.take(&path, characters) {
                Ok(()) => place.open(&path, false, None),
                Err(why) => {
                    place.close(&path);
                    place.known.lock().unwrap().insert(path.clone());
                    said.words += &format!("{NOT_OPEN}{why}");
                }
            }
            Ok(said)
        })
    }

    /// Adds to the end of a file, or makes it where there is none.
    fn adds(&self, path: String, text: String) -> Asked<'static, Result<Said, String>> {
        let place = self.clone();
        let look = Work::Look { folder: self.folder(), expanded: folders_above(&path), open: vec![path.clone()], needs: Some(path.clone()) };
        let asked = self.home.ask(look);
        Box::pin(async move {
            let look: Look = serde_json::from_str(&asked.await?.words).map_err(|problem| format!("what the machine said of {path} could not be read: {problem}"))?;
            let is_new = !look.tree.iter().any(|seen| seen.path == path);
            let whole = match look.files.into_iter().find(|file| file.path == path) {
                _ if is_new => text,
                Some(Text { problem: None, cut: false, text: before, .. }) => {
                    let between = if before.is_empty() || before.ends_with('\n') { "" } else { "\n" };
                    format!("{before}{between}{text}")
                }
                Some(Text { problem: Some(problem), .. }) => return Err(format!("{path}: {problem}")),
                _ => return Err(format!("{path} is too long to be added to so: do it with a command")),
            };
            let said = place.written(path, whole).await?;
            Ok(Said { words: said.words + AT_THE_END, ..said })
        })
    }

    fn edits(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let read = parts_but(input, Some(1), "edit(app.py, the old text as a block, the new text as a block)").and_then(|[path, old, new]| Ok((self.file(&path.text)?, old.lines(), new.lines(), as_file(&new))));
        let read = match read {
            Ok((path, old, new, added)) if old.is_empty() && !new.is_empty() => return self.adds(path, added),
            read => read.map(|(path, old, new, _)| (path, old, new)),
        };
        match read {
            Ok((_, old, new)) if old.is_empty() || old == new => failed("give the old text, then another in its place".to_string()),
            Ok((path, old, new)) => self.changes(path, old, new),
            Err(why) => failed(why),
        }
    }

    /// Where the old text is not in the file, opens it: a model that never read it goes on guessing.
    fn changes(&self, path: String, old: String, new: String) -> Asked<'static, Result<Said, String>> {
        let place = self.clone();
        Box::pin(async move {
            let work = Work::Edit { folder: place.folder(), path: path.clone(), old: old.clone(), new: new.clone() };
            let why = match place.home.ask(work).await {
                Ok(said) => {
                    place.read.lock().unwrap().get_mut(&path).into_iter().for_each(|text| *text = text.replacen(&old, &new, 1));
                    return Ok(said);
                }
                Err(why) => why,
            };
            let is_open = place.opened().iter().any(|open| open.path == path);
            match place.opens(&path).await {
                Ok(_) if !is_open && place.opened().iter().any(|open| open.path == path) => Err(format!("{why}. Its text is in # Open now")),
                _ => Err(why),
            }
        })
    }
}

/// What the line of a file begins its last part with that was written and not opened.
const NOT_OPEN: &str = ". It is not open: ";
/// And that of one that was added to, which opened it as writing it whole does.
const AT_THE_END: &str = " (added at its end)";
/// The most lines of an outline.
const MOST_OUTLINE: usize = 60;
const FOLDER_OPENED: &str = "opened the folder";

fn failed(why: String) -> Asked<'static, Result<Said, String>> {
    Box::pin(async move { Err(why) })
}

/// `src/data/a.py` → `src`, `src/data`.
fn folders_above(path: &str) -> Vec<String> {
    path.match_indices('/').map(|(at, _)| path[..at].to_string()).collect()
}

impl Live for Place {
    fn missing(&self) -> Option<String> {
        self.home.refused().err()
    }

    fn description(&self) -> Option<String> {
        Some(self.about_files())
    }

    fn context(&self) -> String {
        if let Err(problem) = self.home.site() {
            return format!("there is no folder to work in: {problem}. The person can change that on the Agents page or in Settings");
        }
        let (look, problem) = self.last();
        if !self.is_in_use() {
            return format!("your folder is {}; what is in it is shown here once you open, write or run something", self.folder());
        }
        let mut said = vec![format!("Your folder is {}. This is how it is now: each open file, then the list of all that is in it.", self.folder())];
        if let Some(problem) = problem {
            said = vec![format!("Your folder is {}. It could not be looked at just now: {problem}\nThis is how it was before: each open file, then the list of all that is in it.", self.folder())];
        }
        // The list has every size in it. It stands after the texts, so that a file written leaves the
        // texts before it as the model's server has them.
        let opened: Vec<Open> = self.opened().into_iter().filter(|open| !open.is_folder).collect();
        said.extend(texts(&opened, &look.files, self.room.lock().unwrap().most));
        if look.asleep {
            said.push("\nThe machine does not run yet; what you wrote waits for it here. It starts with your first command, by itself.".to_string());
        }
        said.push("\nIn the folder:".to_string());
        let line = |entry: &Entry| match entry {
            Entry { path, is_folder: true, .. } => format!("{path}/"),
            Entry { path, size, is_open, .. } => format!("{path} ({size} bytes{})", if *is_open { ", open" } else { "" }),
        };
        let entries = self.entries(&look);
        said.extend(entries.iter().map(line));
        if entries.is_empty() {
            said.push(if look.used { "(not known until the machine runs)" } else { "(empty)" }.to_string());
        }
        said.join("\n")
    }

    fn held(&self) -> Vec<(String, usize)> {
        self.shown().into_iter().map(|(path, characters)| (path, characters)).collect()
    }

    fn fits(&self, characters: Option<usize>) {
        self.room.lock().unwrap().most = characters;
    }

    /// Not known where nothing of it was seen yet, nor where it may be in a folder within it, which may not have been
    /// looked into. (None that is made anew by a tool has it.)
    fn has(&self, file: &str) -> Option<bool> {
        let (look, problem) = self.last();
        if !self.is_in_use() || problem.is_some() || look.used {
            return None;
        }
        if look.tree.iter().any(|seen| !seen.dir && is_named(&seen.path, file)) {
            return Some(true);
        }
        let is_made = |path: &str| path.starts_with('.') || ["__pycache__", "node_modules", "venv", "target"].contains(&path);
        (!look.tree.is_empty() && !look.tree.iter().any(|seen| seen.dir && !is_made(&seen.path))).then_some(false)
    }

    fn is_brought(&self) {
        self.use_it();
    }

    fn stands(&self) -> bool {
        !self.opened().is_empty()
    }

    fn closes(&self, name: &str) -> bool {
        let Ok(path) = self.path(name) else { return false };
        let is_open = self.opened().iter().any(|open| open.path == path);
        let was = self.shown().get(&path).copied().unwrap_or(0);
        self.close(&path);
        let free = self.room.lock().unwrap().free.clone();
        free.give(was);
        is_open
    }

    fn close_all(&self) -> Vec<String> {
        let shown: usize = self.shown().values().sum();
        self.room.lock().unwrap().free.give(shown);
        std::mem::take(&mut self.in_this_folder().1).into_iter().map(|open| open.path).collect()
    }

    fn takes_from(&self, free: &Free) {
        self.room.lock().unwrap().free = free.clone();
    }

    fn replay(&self, messages: &[Message]) {
        if messages.iter().any(|message| message.role == Role::Tool && ["files.", "terminal."].iter().any(|artifact| message.words.starts_with(artifact))) {
            self.use_it();
        }
        // What was open in the place before is not in this one.
        let since = messages.iter().rposition(|message| Called::done_in(message, "env").is_some_and(|called| called.name == "create"));
        let messages = &messages[since.map_or(0, |at| at + 1)..];
        if since.is_some() {
            self.in_this_folder().1.clear();
        }
        for message in messages {
            if goal::change(message) == Some(goal::Change::Cleared) {
                self.close_all();
            }
            if let Some(skills::Change::Closed(names)) = skills::change(message) {
                names.iter().filter_map(|name| self.path(name).ok()).for_each(|path: String| self.close(&path));
            }
            let Some(called) = Called::done_in(message, "files") else { continue };
            if called.name == "open" {
                let Ok((path, lines)) = self.path_and_lines(&called.input) else { continue };
                if !path.is_empty() && !called.result.contains(NOT_OPEN) {
                    self.open(&path, called.result.starts_with(FOLDER_OPENED), lines);
                }
                continue;
            }
            // The path of `write` is the first of its parts; the others have only a path.
            let Some(path) = block::parts(&called.input, 2).ok().and_then(|parts| self.path(&parts[0].text).ok()) else { continue };
            match called.name.as_str() {
                "write" | "edit" if called.result.contains(NOT_OPEN) => {
                    self.close(&path);
                    self.known.lock().unwrap().insert(path);
                }
                "write" => self.open(&path, false, None),
                // Only what adds to the end opens its file; any other leaves it as it was.
                "edit" if called.result.ends_with(AT_THE_END) => self.open(&path, false, None),
                // (In a history from before 2026-12-25.)
                "close" => self.close(&path),
                _ => {}
            }
        }
    }

    fn refresh(&self) -> Asked<'static, Result<(), String>> {
        if !self.is_in_use() {
            return Box::pin(async { Ok(()) });
        }
        let looked = self.look(None);
        Box::pin(async move { looked.await.map(drop) })
    }
}

/// The open files whose text there is room for, the last opened first, each with its characters. `most`:
/// what this prompt has for them, where the window is known.
fn fitting(opened: &[Open], files: &[Text], most: Option<usize>) -> BTreeMap<String, usize> {
    let mut room = most.unwrap_or(MOST_OPEN);
    let mut shown = BTreeMap::new();
    for open in opened.iter().rev() {
        let Some(file) = files.iter().find(|file| file.path == open.path && file.problem.is_none()) else { continue };
        let length = open.seen(&file.text).chars().count();
        if length <= room {
            room -= length;
            shown.insert(open.path.clone(), length);
        }
    }
    shown
}

/// What a long file is made of, for whoever cannot have it whole: the lines that begin a part of it, by their
/// numbers. What such a line is differs by the language: here, one with no space before it, or that names a
/// function.
fn outline(path: &str, text: &str) -> String {
    let begins = |line: &&str| {
        let bare = line.trim_start();
        let names_one = ["fn ", "pub fn ", "async fn ", "pub async fn ", "def ", "async def ", "function ", "class "].iter().any(|word| bare.starts_with(word));
        let is_left = bare.len() == line.len() && !["//", "/*", "*", "use ", "import ", "from ", "}", ")", "]", "<!--", "\"\"\"", "#!", "#["].iter().any(|word| bare.starts_with(word));
        !bare.is_empty() && (names_one || is_left)
    };
    let parts: Vec<(usize, &str)> = text.lines().enumerate().filter(|(_, line)| begins(line)).collect();
    // Of too many, as many as are read at a glance, from the first to the last.
    let every = parts.len().div_ceil(MOST_OUTLINE).max(1);
    let line = |(n, line): &(usize, &str)| format!("{}: {}", n + 1, line.trim_end().chars().take(100).collect::<String>());
    let lines: Vec<String> = parts.iter().step_by(every).map(line).collect();
    format!("It has {} lines. files.open({path}, 1-80) opens a part. What begins where:\n{}", text.lines().count(), lines.join("\n"))
}

/// Each open file under its path, with its text when there is room for it.
fn texts(opened: &[Open], files: &[Text], most: Option<usize>) -> Vec<String> {
    let shown = fitting(opened, files, most);
    let mut said = Vec::new();
    for open in opened {
        let title = format!("\n### {}", open.path);
        let Some(file) = files.iter().find(|file| file.path == open.path) else {
            said.push(format!("{title}\n(not read yet)"));
            continue;
        };
        if let Some(problem) = &file.problem {
            said.push(format!("{title}\n({problem}. skills.close({}) takes it off this list.)", open.path));
            continue;
        }
        if !shown.contains_key(&open.path) {
            let length = file.text.chars().count();
            said.push(format!("{title}\n(its {length} characters are not shown: too much is open. Close what you do not need, then open this again.)"));
            continue;
        }
        let cut = if file.cut { "\n(the file goes on: this is only its beginning. Read the rest with a command.)" } else { "" };
        let text = open.seen(&file.text);
        let part = open.lines.map_or(String::new(), |(first, last)| format!("\n(lines {first} to {last} of {})", file.text.lines().count()));
        said.push(format!("{title}{part}\n{}{cut}", block::write(text.strip_suffix('\n').unwrap_or(&text))));
    }
    said
}

/// A terminal needs its machine started and its folder made, once; what is in it is for `files` to
/// say. It says which commands go on by themselves, and how each is.
struct Ready(Place);

impl Live for Ready {
    fn missing(&self) -> Option<String> {
        self.0.missing()
    }

    fn description(&self) -> Option<String> {
        Some(self.0.about_commands())
    }

    fn context(&self) -> String {
        let Runs { runs, port } = self.0.runs();
        let port = port.map_or(String::new(), |port| format!("; $PORT is {port} there, the port of your folder and of no other"));
        let here = format!("commands start in {}{port}", self.0.folder());
        if runs.is_empty() {
            return here;
        }
        format!("{here}\nStarted with terminal.start:\n{}", runs.iter().map(told).collect::<Vec<_>>().join("\n"))
    }

    fn stands(&self) -> bool {
        !self.0.runs().runs.is_empty()
    }

    fn replay(&self, messages: &[Message]) {
        if messages.iter().any(|message| message.role == Role::Tool && message.words.starts_with("terminal.")) {
            self.0.use_it();
        }
    }

    fn refresh(&self) -> Asked<'static, Result<(), String>> {
        if !self.0.is_in_use() {
            return Box::pin(async { Ok(()) });
        }
        let is_known = self.0.desk.looks.lock().unwrap().contains_key(&self.0.home.key());
        let place = self.0.clone();
        Box::pin(async move {
            if !is_known {
                place.look(None).await?;
            }
            place.look_at_runs().await
        })
    }
}

/// `web: running, on port 8000: python3 -m http.server $PORT`, then the last it wrote. Not for how
/// long: that would be another text at every step.
fn told(run: &Run) -> String {
    let ports = run.ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    let ports = if ports.is_empty() { String::new() } else { format!(", on port {ports}") };
    let code = run.code.map_or(String::new(), |code| format!(" with exit code {code}"));
    let last: String = run.last.iter().map(|line| format!("\n    {line}")).collect();
    format!("- {}: {}{code}{ports}: {}{last}", run.name, run.state, run.command)
}
