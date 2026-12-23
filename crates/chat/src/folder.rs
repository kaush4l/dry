//! folder.rs: an agent's own folder in the instance, the Linux machine the person sees too. Two
//! artifacts work in it: `files` shows what is there and holds files open, `terminal` runs commands.
//!
//! ```text
//! files.open(app.py) ─► one look: is it there? a file, or a folder? ─► kept in `opened`
//! before each prompt  ─► one look (Work::Look) ─► Looks, beside the desk
//! # Context           ◄─ the last look: the entries, then each open file's text
//! ```
//!
//! What is open is kept nowhere: it is read back from the history's `files.…` lines. What the person
//! opens in the page's list is such a line too (`open_for`). The last look is kept while the app runs,
//! so a page shows the folder without starting the machine.
//!
//! The machine takes a while to start, and most chats never need it. So a folder is looked at before
//! a prompt only when it is worked in: from the start for an agent whose file says `folder: …`, and for
//! any other once one of these tools was called in its chat.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use engine::format::block;
use engine::inference::Asked;
use engine::tool::{Artifact, Call, Called, Live, Made, Part, Tool};
use engine::{EngineSpec, Error, Message, ReactEngine, Role, Said, Store, Toolbox};
use serde::Deserialize;

use crate::desk::{Desk, Wish, Work, as_file, parts, unquoted};
use crate::team::as_it_works;
use crate::{Entry, Folder, agents, canvas, preview};

/// The home folder of the person's terminal in the instance.
const HOME: &str = "/home/user";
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

/// What the machine answers to `Work::Runs`.
#[derive(Debug, Default, Deserialize)]
struct Runs {
    #[serde(default)]
    runs: Vec<Run>,
}

/// How each folder was at the last look, and why a later one failed.
pub(crate) type Looks = Arc<Mutex<BTreeMap<String, (Look, Option<String>)>>>;

/// One agent's folder, as its engine works in it.
#[derive(Clone)]
struct Place {
    desk: Desk,
    agent: String,
    home: Home,
    /// What is open, the last opened last.
    opened: Arc<Mutex<Vec<Open>>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Open {
    path: String,
    is_folder: bool,
}

/// The artifacts, each made for the agent whose folder it is in.
pub fn made(desk: &Desk) -> Vec<Made> {
    let (files, terminal, preview) = (desk.clone(), desk.clone(), desk.clone());
    vec![
        Made { name: "files".into(), make: Arc::new(move |spec| Place::of(&files, spec).files().into()) },
        Made { name: "terminal".into(), make: Arc::new(move |spec| Place::of(&terminal, spec).terminal().into()) },
        Made { name: "preview".into(), make: Arc::new(move |_| preview::artifact(&preview).into()) },
    ]
}

/// The person opens a file or a folder for an agent, in the page's list: the same as the agent's own
/// `files.open`, and kept as it is, in the history. An agent that works has it in its next prompt.
pub fn open_for(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str, path: &str, is_folder: bool) -> Result<(), Error> {
    let opened = if is_folder { FOLDER_OPENED } else { "opened" };
    keep_for(files, toolbox, agent, "files.open", path, |path| format!("{opened} {path}, by the person"))
}

/// The person closes one: the same as the agent's own `files.close`.
pub fn close_for(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str, path: &str) -> Result<(), Error> {
    keep_for(files, toolbox, agent, "files.close", path, |path| format!("closed {path}, by the person"))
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
    Some(Folder { path: place.home.name(), entries: place.entries(&place.last().0), runs: place.runs() })
}

fn place_of(engine: &ReactEngine) -> Option<&Place> {
    let files = engine.tools.parts.iter().find_map(|part| match part {
        Part::Artifact(artifact) if artifact.name == "files" => artifact.context.as_deref(),
        _ => None,
    })?;
    // From "anything that says something of itself" back to the one kind made here.
    (files as &dyn Any).downcast_ref::<Place>()
}

/// Where an agent works, from the home folder. A new agent's folder may hold what a deleted one of its
/// name left there: then it takes the next that is free, `dev/ada-2`, and its file says so. That is
/// looked at when it first needs the machine; until then this is the folder it would have.
#[derive(Clone)]
pub(crate) struct Home {
    desk: Desk,
    agent: String,
    name: Arc<Mutex<String>>,
    is_new: Arc<AtomicBool>,
}

impl Home {
    pub fn of(desk: &Desk, spec: &EngineSpec) -> Self {
        Home { desk: desk.clone(), agent: spec.name.clone(), name: Arc::new(Mutex::new(name_of(spec))), is_new: Arc::new(AtomicBool::new(spec.new_folder)) }
    }

    /// Nobody has looked yet whether it is free. Another tool of the agent, or the page, may have
    /// settled it meanwhile: the agent's file says so.
    pub fn is_new(&self) -> bool {
        if self.is_new.load(Ordering::Relaxed)
            && let Some(files) = self.desk.files()
            && let Ok(spec) = as_it_works(&files, &self.agent, &mut Vec::new())
            && !spec.new_folder
        {
            *self.name.lock().unwrap() = name_of(&spec);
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
        format!("{HOME}/{}", self.name())
    }

    /// Before the machine is used for this agent: from here on its folder stays the same.
    pub async fn settle(&self) -> Result<(), String> {
        let Some(files) = self.desk.files().filter(|_| self.is_new()) else { return Ok(()) };
        let own = self.name();
        let every: Vec<EngineSpec> = agents::agents(&files).iter().filter_map(|name| agents::agent(&files, name).ok()).collect();
        // One on a team works in its maker's: that one is new.
        let Some(owner) = every.iter().find(|spec| spec.new_folder && name_of(spec) == own).map(|spec| spec.name.clone()) else { return Ok(()) };
        let is_others = |folder: &String| every.iter().any(|spec| spec.name != owner && spec.team.is_none() && name_of(spec) == *folder);
        for number in 1..=MOST_FOLDERS {
            let folder = if number == 1 { own.clone() } else { format!("{own}-{number}") };
            if is_others(&folder) || holds_files(&self.desk, &folder).await? {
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
/// settled, and looked at, and any look starts a machine that does not run.
pub async fn start(files: &Arc<dyn Store>, toolbox: &Toolbox, agent: &str) -> Result<(), Error> {
    let engine = crate::engine(files, toolbox, agent, crate::inference(&crate::Settings::default()))?;
    let home = homes(&engine).next();
    let Some(home) = home else { return Ok(()) };
    home.settle().await.map_err(Error::Machine)?;
    holds_files(&home.desk, &home.name()).await.map(|_| ()).map_err(Error::Machine)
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

async fn holds_files(desk: &Desk, folder: &str) -> Result<bool, String> {
    let look = Work::Look { folder: format!("{HOME}/{folder}"), expanded: Vec::new(), open: Vec::new() };
    let came = desk.ask(Wish::Instance(look)).await?;
    let look: Look = serde_json::from_str(&came.words).map_err(|problem| format!("what the machine said of {folder} could not be read: {problem}"))?;
    Ok(!look.tree.is_empty())
}

/// An agent's folder, from the home folder: the one its file names, else one of its own.
pub fn name_of(spec: &EngineSpec) -> String {
    let given = spec.folder.as_deref().unwrap_or_default();
    let given = given.trim().trim_start_matches(HOME).trim_start_matches('~').trim_matches('/');
    if given.is_empty() { own_name(&spec.name) } else { given.to_string() }
}

/// The folder of an agent whose file names none.
pub(crate) fn own_name(agent: &str) -> String {
    format!("dev/{agent}")
}

/// Whether this is the folder an agent has when nobody chose one: `dev/ada`, or `dev/ada-2`.
pub(crate) fn is_own(agent: &str, folder: &str) -> bool {
    let Some(rest) = folder.strip_prefix(&own_name(agent)) else { return false };
    rest.is_empty() || rest.strip_prefix('-').is_some_and(|number| number.parse::<usize>().is_ok())
}

impl Place {
    fn of(desk: &Desk, spec: &EngineSpec) -> Self {
        let place = Place { desk: desk.clone(), agent: spec.name.clone(), home: Home::of(desk, spec), opened: Arc::default() };
        if spec.folder.is_some() {
            place.use_it();
        }
        place
    }

    /// From now on it is looked at before every prompt.
    fn use_it(&self) {
        self.desk.in_use.lock().unwrap().insert(self.home.name());
    }

    fn is_in_use(&self) -> bool {
        // What is known of a folder of its name is of another's work.
        !self.home.is_new() && self.desk.in_use.lock().unwrap().contains(&self.home.name())
    }

    /// The commands started in this folder, or in one inside it.
    fn runs(&self) -> Vec<Run> {
        let is_here = |run: &Run| run.folder.strip_prefix(&self.folder()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        self.desk.runs.lock().unwrap().iter().filter(|run| is_here(run)).cloned().collect()
    }

    /// Asks the machine for the commands started in it.
    fn look_at_runs(&self) -> Asked<'static, Result<(), String>> {
        let (asked, runs) = (self.desk.ask(Wish::Instance(Work::Runs)), self.desk.runs.clone());
        Box::pin(async move {
            let answer: Runs = serde_json::from_str(&asked.await?.words).map_err(|problem| format!("what the machine said of its commands could not be read: {problem}"))?;
            *runs.lock().unwrap() = answer.runs;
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
        self.desk.looks.lock().unwrap().get(&self.home.name()).cloned().unwrap_or_default()
    }

    fn opened(&self) -> Vec<Open> {
        self.opened.lock().unwrap().clone()
    }

    /// One opened again is the last opened.
    fn open(&self, path: &str, is_folder: bool) {
        self.close(path);
        self.opened.lock().unwrap().push(Open { path: path.to_string(), is_folder });
    }

    fn close(&self, path: &str) {
        self.opened.lock().unwrap().retain(|open| open.path != path);
    }

    /// Looks at the folder, with `also` as if it were open, and keeps what was seen.
    fn look(&self, also: Option<&str>) -> Asked<'static, Result<Look, String>> {
        let opened = self.opened();
        let folders = opened.iter().filter(|open| open.is_folder).map(|open| open.path.clone());
        let holding = opened.iter().map(|open| open.path.as_str()).chain(also).flat_map(folders_above);
        let expanded: BTreeSet<String> = folders.chain(holding).collect();
        let open = opened.iter().filter(|open| !open.is_folder).map(|open| open.path.clone()).collect();
        let asked = self.desk.ask(Wish::Instance(Work::Look { folder: self.folder(), expanded: expanded.into_iter().collect(), open }));
        let place = self.clone();
        Box::pin(async move {
            let read = |said: Said| serde_json::from_str::<Look>(&said.words).map_err(|problem| format!("what the machine said of it could not be read: {problem}"));
            let came = asked.await.and_then(read);
            let name = place.home.name();
            let mut looks = place.desk.looks.lock().unwrap();
            let kept = looks.entry(name).or_default();
            match &came {
                Ok(look) => *kept = (look.clone(), None),
                Err(problem) => kept.1 = Some(problem.clone()),
            }
            came
        })
    }

    /// A path as the folder names it: `./a`, `~/dev/builder/a` and `/home/user/dev/builder/a` are `a`.
    /// The folder itself is empty.
    fn path(&self, written: &str) -> Result<String, String> {
        let written = unquoted(written).trim();
        let whole = written.strip_prefix('~').map_or(written.to_string(), |rest| format!("{HOME}{rest}"));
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
            self.tool("open", &["path"], "Opens a file: its text is in # Context from your next answer on, always as the file is then. Of a folder, lists what is in it.", |place, input| place.opens(input)),
            self.tool("close", &["path"], "Closes one, to make room.", |place, input| {
                let closed = place.path(input).map(|path| {
                    place.close(&path);
                    Said::from(format!("closed {path}"))
                });
                Box::pin(async move { closed })
            }),
            self.tool("write", &["path", "text"], "Writes a whole file, with the folders it needs, and opens it: write(app.py, the text as a block).", |place, input| place.writes(input)),
            self.tool("edit", &["path", "old", "new"], "Changes one place in a file: old is text that the file holds once, to the letter; new goes in its place. edit(app.py, a block, a block).", |place, input| place.edits(input)),
        ];
        let description = "Your folder in a Linux machine: what is in it, and the text of the files you open. A path is from this folder. Nothing there reaches the person's computer, so nobody is asked first.";
        Artifact { name: "files".into(), description: description.into(), parts, context: Some(Arc::new(self.clone())) }
    }

    fn terminal(&self) -> Artifact {
        let run = self.tool("run", &["command"], "Runs a command in your folder and gives what it wrote and its exit code: [exit 0] is success, and [stopped: …] that its time ran out. One of several lines, or with quotes, goes in a block. Each starts anew in your folder, cannot be typed into, and is stopped after ten minutes.", |place, input| {
            let command = input.trim();
            // Quotes round the whole are the model's; quotes inside are the command's.
            let command = Some(unquoted(command)).filter(|inside| !inside.contains('"')).unwrap_or(command);
            if command.is_empty() {
                return failed("give the command to run: run(ls -l)".to_string());
            }
            place.desk.ask(Wish::Instance(Work::Run { folder: place.folder(), command: command.to_string(), by: place.agent.clone() }))
        });
        let named = |name: &str, description: &str, work: fn(&Place, &str) -> Asked<'static, Result<Said, String>>| self.tool(name, &["name"], description, work);
        let parts = vec![
            run,
            self.tool("start", &["name", "command"], "Starts a command that goes on by itself, such as a server, under a name you give it: start(web, python3 -m http.server 8000 --bind 127.0.0.1). It runs until you stop it, and # Context shows how it is.", |place, input| match parts(input, "start(web, python3 app.py)") {
                Ok([name, command]) => place.desk.ask(Wish::Instance(Work::Start { folder: place.folder(), name: name.text, command: command.lines().trim().to_string() })),
                Err(why) => failed(why),
            }),
            named("output", "The last hundred lines that one wrote.", |place, name| place.of_run(name, |name| Work::Output { name })),
            named("suspend", "Holds one where it is; resume lets it go on.", |place, name| place.of_run(name, |name| Work::Suspend { name })),
            named("resume", "Lets a suspended one go on.", |place, name| place.of_run(name, |name| Work::Resume { name })),
            named("stop", "Ends one. To start it anew after a change: stop it, then start it.", |place, name| place.of_run(name, |name| Work::Stop { name })),
        ];
        let description = "Runs commands in a Linux machine: Alpine Linux, with a BusyBox sh and Python 3 with its standard library. It has Bun too, for JavaScript and TypeScript; no other compiler. Of the network it reaches only the package indexes, of Python and of npm.";
        Artifact { name: "terminal".into(), description: description.into(), parts, context: Some(Arc::new(Ready(self.clone()))) }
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
        Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call })
    }

    fn of_run(&self, name: &str, work: fn(String) -> Work) -> Asked<'static, Result<Said, String>> {
        match unquoted(name).trim() {
            "" => failed("give the name it was started with; # Context lists them".to_string()),
            name => self.desk.ask(Wish::Instance(work(name.to_string()))),
        }
    }

    fn opens(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let path = match self.path(input) {
            Ok(path) if path.is_empty() => return Box::pin(async { Ok(Said::from("your folder is always shown".to_string())) }),
            Ok(path) => path,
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
            place.open(&path, seen.dir);
            Ok(Said::from(if seen.dir { format!("{FOLDER_OPENED} {path}") } else { format!("opened {path}: its text is in # Context") }))
        })
    }

    fn writes(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let read = parts(input, "write(app.py, the text as a block)").and_then(|[path, text]| Ok((self.file(&path.text)?, as_file(&text))));
        let (path, text) = match read {
            Ok(read) => read,
            Err(why) => return failed(why),
        };
        let place = self.clone();
        let asked = self.desk.ask(Wish::Instance(Work::Write { folder: self.folder(), path: path.clone(), text }));
        Box::pin(async move {
            let said = asked.await?;
            place.open(&path, false);
            Ok(said)
        })
    }

    fn edits(&self, input: &str) -> Asked<'static, Result<Said, String>> {
        let read = parts(input, "edit(app.py, the old text as a block, the new text as a block)").and_then(|[path, old, new]| Ok((self.file(&path.text)?, old.lines(), new.lines())));
        match read {
            Ok((_, old, new)) if old.is_empty() || old == new => failed("give the old text, then another in its place".to_string()),
            Ok((path, old, new)) => self.desk.ask(Wish::Instance(Work::Edit { folder: self.folder(), path, old, new })),
            Err(why) => failed(why),
        }
    }
}

const FOLDER_OPENED: &str = "opened the folder";

fn failed(why: String) -> Asked<'static, Result<Said, String>> {
    Box::pin(async move { Err(why) })
}

/// `src/data/a.py` → `src`, `src/data`.
fn folders_above(path: &str) -> Vec<String> {
    path.match_indices('/').map(|(at, _)| path[..at].to_string()).collect()
}

impl Live for Place {
    fn context(&self) -> String {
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
        said.extend(texts(&opened, &look.files));
        said.push("\nIn the folder:".to_string());
        let line = |entry: &Entry| match entry {
            Entry { path, is_folder: true, .. } => format!("{path}/"),
            Entry { path, size, is_open, .. } => format!("{path} ({size} bytes{})", if *is_open { ", open" } else { "" }),
        };
        let entries = self.entries(&look);
        said.extend(entries.iter().map(line));
        if entries.is_empty() {
            said.push("(empty)".to_string());
        }
        said.join("\n")
    }

    fn held(&self) -> Vec<(String, usize)> {
        let (look, opened) = (self.last().0, self.opened());
        let shown = fitting(&opened, &look.files);
        shown.into_iter().map(|(path, characters)| (format!("files.close({path})"), characters)).collect()
    }

    fn replay(&self, messages: &[Message]) {
        if messages.iter().any(|message| message.role == Role::Tool && ["files.", "terminal."].iter().any(|artifact| message.words.starts_with(artifact))) {
            self.use_it();
        }
        for called in Called::done(messages, "files") {
            // The path of `write` is the first of its parts; the others have only a path.
            let Some(path) = block::parts(&called.input, 2).ok().and_then(|parts| self.path(&parts[0].text).ok()) else { continue };
            match called.name.as_str() {
                "open" if path.is_empty() => {}
                "open" => self.open(&path, called.result.starts_with(FOLDER_OPENED)),
                "write" => self.open(&path, false),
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

/// The open files whose text there is room for, the last opened first, each with its characters.
fn fitting(opened: &[Open], files: &[Text]) -> BTreeMap<String, usize> {
    let mut room = MOST_OPEN;
    let mut shown = BTreeMap::new();
    for open in opened.iter().rev() {
        let Some(file) = files.iter().find(|file| file.path == open.path && file.problem.is_none()) else { continue };
        let length = file.text.chars().count();
        if length <= room {
            room -= length;
            shown.insert(open.path.clone(), length);
        }
    }
    shown
}

/// Each open file under its path, with its text when there is room for it.
fn texts(opened: &[Open], files: &[Text]) -> Vec<String> {
    let shown = fitting(opened, files);
    let mut said = Vec::new();
    for open in opened {
        let title = format!("\n### {}", open.path);
        let Some(file) = files.iter().find(|file| file.path == open.path) else {
            said.push(format!("{title}\n(not read yet)"));
            continue;
        };
        if let Some(problem) = &file.problem {
            said.push(format!("{title}\n({problem}. files.close({}) takes it off this list.)", open.path));
            continue;
        }
        if !shown.contains_key(&open.path) {
            let length = file.text.chars().count();
            said.push(format!("{title}\n(its {length} characters are not shown: too much is open. Close what you do not need, then open this again.)"));
            continue;
        }
        let cut = if file.cut { "\n(the file goes on: this is only its beginning. Read the rest with a command.)" } else { "" };
        said.push(format!("{title}\n{}{cut}", block::write(file.text.strip_suffix('\n').unwrap_or(&file.text))));
    }
    said
}

/// A terminal needs its machine started and its folder made, once; what is in it is for `files` to
/// say. It says which commands go on by themselves, and how each is.
struct Ready(Place);

impl Live for Ready {
    fn context(&self) -> String {
        let here = format!("commands start in {}", self.0.folder());
        let runs = self.0.runs();
        if runs.is_empty() {
            return here;
        }
        format!("{here}\nStarted with terminal.start:\n{}", runs.iter().map(told).collect::<Vec<_>>().join("\n"))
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
        let is_known = self.0.desk.looks.lock().unwrap().contains_key(&self.0.home.name());
        let place = self.0.clone();
        Box::pin(async move {
            if !is_known {
                place.look(None).await?;
            }
            place.look_at_runs().await
        })
    }
}

/// `web: running, on port 8000: python3 -m http.server 8000`, then the last it wrote. Not for how
/// long: that would be another text at every step.
fn told(run: &Run) -> String {
    let ports = run.ports.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
    let ports = if ports.is_empty() { String::new() } else { format!(", on port {ports}") };
    let code = run.code.map_or(String::new(), |code| format!(" with exit code {code}"));
    let last: String = run.last.iter().map(|line| format!("\n    {line}")).collect();
    format!("- {}: {}{code}{ports}: {}{last}", run.name, run.state, run.command)
}
