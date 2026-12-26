//! The missions, as the host runs them: a thread for each that has something to do, and what its agents ask of
//! this computer. A window only shows them, so that all goes on under `dry serve` as well.
//!
//! ```text
//!   the host looks ─► keep_up: which has something to do? ─► a thread: chat's `mission::run` ─► it rests ─► wake
//!                       │                                         │ files, commands, servers
//!                       │                                         ▼
//!                       │                       a thread for each: this computer, each command held to the folder
//!                       └► what was made is to be seen, or no longer ─► its server is started, or ended
//! ```
//!
//! A command that nobody is asked about is one the system holds to the mission's folder (`dry_agent::computer`,
//! `hold.rs`). Where the person gave no yes for the folder, or this computer can hold nothing, each command waits for
//! theirs: a question of the mission, which anybody they let steer can answer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use chat::desk::{Request, main_of};
use chat::folder::{Run, Runs};
use chat::mission::run::{APP, Hands, Rest, is_going};
use chat::mission::{self, Mission, Question, State};
use chat::quest::moment::{Moment, Moments};
use chat::{Answer, Choices, Machine, Machines, Themes, Wish, Work};
use engine::{Said, Stop};
use serde_json::{Value, json};

use crate::desk::Came;
use crate::models::{Current, swap, think};
use crate::store::Store;
use crate::{host, place, state};

/// How long the host waits, as it stops, for those who work to let go and for what they run to end.
const LETS_GO: Duration = Duration::from_secs(5);
/// The shortest time between two words that something changed, and the longest without one: so the clock of a long
/// call goes on where it is shown.
const TOLD_EVERY: Duration = Duration::from_millis(300);
const TOLD_AT_LEAST: Duration = Duration::from_secs(crate::moments::CLOCK_EVERY as u64);
const REFUSED: &str = "The person said no to this command, so it was not run. Do not try it in other words: go on without it, or ask them what they want instead.";
const NOT_ASKED: &str = "The mission was stopped before the person answered, so this was not run.";
const LET_GO: &str = "let go of: nobody waits for it any more";

/// What everybody who works on a mission does now, for whoever shows them: one host runs in a program.
static NOW: std::sync::LazyLock<Moments> = std::sync::LazyLock::new(Moments::default);

/// What this one does at this moment; none where another program works on it, or nobody does.
pub fn moment(mission: &str, agent: &str) -> Option<Moment> {
    NOW.all().get(mission)?.at.get(agent).cloned()
}

/// What a mission started, in its folder and in the copies its workers have.
pub fn runs(state: &Path, home: &str, mission: &Mission) -> Result<Vec<Run>, String> {
    let mut every = Vec::new();
    for folder in folders(home, mission)? {
        let came = on_the_computer(state, home, "runs", json!({ "folder": folder }))?;
        every.extend(serde_json::from_str::<Runs>(&came).map_err(|problem| problem.to_string())?.runs);
    }
    Ok(every)
}

/// Ends one of those, with all that it started itself.
pub fn stop_run(state: &Path, home: &str, mission: &Mission, name: &str, folder: &str) -> Result<(), String> {
    // (The folder comes from a page: only one of the mission's own is taken.)
    let is_its = folders(home, mission)?.iter().any(|known| known == folder) && runs(state, home, mission)?.iter().any(|run| run.name == name && run.folder == folder);
    if !is_its {
        return Err(format!("{name}: this mission runs nothing by that name there"));
    }
    on_the_computer(state, home, "stop", json!({ "folder": folder, "name": name })).map(|_| ())
}

fn folders(home: &str, mission: &Mission) -> Result<Vec<String>, String> {
    let whole = whole(home, &mission.folder)?;
    let copies = mission.crew.iter().filter(|agent| agent.has_copy).map(|agent| format!("{whole}.copies/{}/own", agent.name)).filter(|folder| Path::new(folder).is_dir());
    Ok(std::iter::once(whole.clone()).chain(copies).collect())
}

/// One thing the host does itself.
fn on_the_computer(state: &Path, home: &str, what: &str, given: Value) -> Result<String, String> {
    let came = pollster::block_on(host::on_this_computer(home, Some(state), what, &given.to_string()))?;
    let read: Value = serde_json::from_str(&came).map_err(|problem| problem.to_string())?;
    if read["failed"] == true { Err(read["words"].as_str().unwrap_or_default().to_string()) } else { Ok(came) }
}

/// One that somebody works on.
struct Going {
    hands: Hands,
    thread: JoinHandle<()>,
}

pub struct Missions {
    folder: PathBuf,
    going: BTreeMap<String, Going>,
    /// Told when one rests: the host's thread then looks again.
    wake: Sender<()>,
    /// Why this computer cannot hold a command to a folder, asked anew as each mission begins to work: what stands in the
    /// way may have been mended since.
    cannot_hold: fn() -> Option<String>,
}

/// What stands for this computer while a mission works: which folder, and what its commands may do.
#[derive(Clone)]
struct Here {
    state: PathBuf,
    mission: String,
    /// The folder that the agents' folders are in, as the settings have it.
    home: String,
    /// The files that the agents and the missions are kept in.
    files: Arc<dyn engine::Store>,
    /// The system can hold a command here, as it was when the mission began to work.
    can_hold: bool,
    /// The app ends: nobody waits for an answer of the person any more.
    stop: Stop,
}

impl Missions {
    pub fn new(folder: &Path, wake: Sender<()>) -> Missions {
        Missions { folder: folder.to_path_buf(), going: BTreeMap::new(), wake, cannot_hold: host::why_it_cannot_hold }
    }

    pub fn running(&self) -> usize {
        self.going.values().filter(|going| !going.thread.is_finished()).count()
    }

    /// Begin each that has something to do, and see to the server of what was made. What could not be done is given
    /// back, a sentence each.
    pub fn keep_up(&mut self, store: &dyn Store) -> Vec<String> {
        self.going.retain(|_, going| !going.thread.is_finished());
        let Ok(files) = store.agents() else { return Vec::new() };
        let mut problems = Vec::new();
        for name in mission::missions(&files).unwrap_or_default() {
            let record = match mission::mission(&files, &name) {
                Ok(record) => record,
                Err(problem) => {
                    problems.push(format!("a mission: {problem}"));
                    continue;
                }
            };
            if self.going.contains_key(&name) || is_going(&name) {
                self.models(&name, store);
                continue;
            }
            if record.is_ending {
                problems.extend(self.ends(&record, &files, store).err().map(|why| format!("{name}: {why}")));
            }
            if record.state == State::AtWork {
                if let Err(why) = self.begin(&record, &files, store) {
                    // (Said in the mission itself, where the person looks for it. They let it go on once that is mended.)
                    problems.extend(mission::stop(&files, &name, &why).err().map(|problem| problem.to_string()));
                    // (Whoever shows it, and whoever tells a phone, looked before this.)
                    let _ = self.wake.send(());
                }
            } else if let Err(why) = self.shows(&record, &files, store) {
                problems.push(format!("{name}: {why}"));
            }
        }
        problems
    }

    /// Another model may be picked, or its key be there, while it goes on.
    fn models(&self, name: &str, store: &dyn Store) {
        if let (Some(going), Ok(choices)) = (self.going.get(name), choices(store, name)) {
            *going.hands.choices.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = choices;
        }
    }

    fn here(&self, record: &Mission, files: &Arc<dyn engine::Store>, store: &dyn Store) -> Result<Here, String> {
        Ok(Here { state: self.folder.clone(), mission: record.name.clone(), home: place::wish(store)?.home, files: files.clone(), can_hold: false, stop: Stop::default() })
    }

    fn begin(&mut self, record: &Mission, files: &Arc<dyn engine::Store>, store: &dyn Store) -> Result<(), String> {
        let here = self.here(record, files, store)?;
        let (why, stop) = ((self.cannot_hold)(), Stop::default());
        let here = Here { can_hold: why.is_none(), stop: stop.clone(), ..here };
        // (Said before anything is asked. Who wants to be asked for each command has nothing to be told of that.)
        let cannot_hold = why.filter(|_| record.may.folder).unwrap_or_default();
        mission::change(files, &record.name, |mission| Ok(mission.cannot_hold = cannot_hold)).map_err(|problem| problem.to_string())?;
        let choices = choices(store, &record.name)?;
        let desk = here.desk(record)?;
        // (No window: nobody picks a theme for a page here.)
        let toolbox = chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &desk);
        let clock = Arc::new(|long| -> engine::inference::Asked<'static, ()> { Box::pin(slept(long)) });
        let hands = Hands { moments: NOW.clone(), stop, ..Hands::new(files.clone(), desk, toolbox, choices, clock) };
        let (goes, name, files, wake) = (hands.clone(), record.name.clone(), files.clone(), self.wake.clone());
        let is_over = Arc::new(AtomicBool::new(false));
        let (over, tell) = (is_over.clone(), self.wake.clone());
        // Whoever shows it is told when something came: now and then, however much comes.
        let tells = move || {
            let (mut seen, mut told) = (mission::news(), Instant::now());
            while !over.load(Ordering::Relaxed) {
                std::thread::sleep(TOLD_EVERY);
                let now = mission::news();
                if std::mem::replace(&mut seen, now) == now && told.elapsed() < TOLD_AT_LEAST {
                    continue;
                }
                told = Instant::now();
                if tell.send(()).is_err() {
                    return;
                }
            }
        };
        std::thread::Builder::new().name(format!("news of {name}")).spawn(tells).map_err(|problem| format!("no thread for the mission: {problem}"))?;
        let thread = std::thread::Builder::new().name(format!("mission {name}")).spawn(move || {
            let came = pollster::block_on(goes.go(&name));
            is_over.store(true, Ordering::Relaxed);
            crate::tools::own::end(&name);
            if let Err(problem) = &came {
                // (Forgotten meanwhile, there is nothing to say it in.)
                let _ = mission::stop(&files, &name, &problem.to_string());
            }
            if !matches!(came, Ok(Rest::LetGo)) {
                let _ = wake.send(()); // the host is gone: then nobody looks
            }
        });
        let thread = thread.map_err(|problem| format!("no thread for the mission: {problem}"))?;
        self.going.insert(record.name.clone(), Going { hands, thread });
        Ok(())
    }

    /// It was stopped, and the host that was to end what it ran is gone: what is left of that ends now.
    fn ends(&self, record: &Mission, files: &Arc<dyn engine::Store>, store: &dyn Store) -> Result<(), String> {
        let here = self.here(record, files, store)?;
        for folder in folders(&here.home, record)?.iter().filter(|folder| Path::new(folder).is_dir()) {
            let there: Runs = serde_json::from_str(&here.asks("runs", json!({ "folder": folder }))?).map_err(|problem| problem.to_string())?;
            for run in there.runs.iter().filter(|run| run.state != "ended") {
                here.asks("stop", json!({ "folder": folder, "name": run.name }))?;
            }
        }
        mission::change(files, &record.name, |mission| Ok(mission.is_ending = false)).map_err(|problem| problem.to_string())
    }

    /// The server of what was made runs while the person wants to see it, and no longer.
    fn shows(&self, record: &Mission, files: &Arc<dyn engine::Store>, store: &dyn Store) -> Result<(), String> {
        if !record.is_open && !record.is_closing && record.port.is_none() {
            return Ok(());
        }
        let here = self.here(record, files, store)?;
        let folder = whole(&here.home, &record.folder)?;
        let runs = || -> Result<Runs, String> { serde_json::from_str(&here.asks("runs", json!({ "folder": folder }))?).map_err(|problem| problem.to_string()) };
        let is_there = runs()?.runs.iter().any(|run| run.name == APP && run.state != "ended");
        let port = match (record.is_open, is_there) {
            (true, false) => {
                here.asks("start", json!({ "folder": folder, "name": APP, "command": record.opens, "held": held(record, &folder) }))?;
                runs()?.port
            }
            (false, true) => here.asks("stop", json!({ "folder": folder, "name": APP })).map(|_| None)?,
            (true, true) => runs()?.port,
            (false, false) => None,
        };
        let seen = |mission: &mut Mission| {
            // (Closed or opened again meanwhile: the next look sees to that.)
            if mission.is_open == record.is_open {
                (mission.port, mission.is_closing) = (port, false);
            }
            Ok(())
        };
        mission::change(files, &record.name, seen).map_err(|problem| problem.to_string())
    }

    /// Everybody lets go, and what they run ends. The records stay as they are: the next host goes on from them.
    pub fn stop_all(&mut self) {
        if self.going.is_empty() {
            return;
        }
        self.going.values().for_each(|going| going.hands.stop.now());
        mission::happened();
        let until = Instant::now() + LETS_GO;
        while self.running() > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.going.clear();
    }
}

/// (It has a thread of its own: nothing else of this program is held up by it.)
async fn slept(long: Duration) {
    let (tell, told) = futures_channel::oneshot::channel::<()>();
    std::thread::spawn(move || {
        let until = Instant::now() + long;
        // Whoever waited may be gone long before: then this ends too.
        while Instant::now() < until && !tell.is_canceled() {
            std::thread::sleep(Duration::from_millis(50).min(long));
        }
        let _ = tell.send(());
    });
    let _ = told.await;
}

/// Who can be asked, with no window: a key is one the environment has. A mission may keep the model it had.
fn choices(store: &dyn Store, mission: &str) -> Result<Choices, String> {
    let preferences: dry_core::Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
    let choices = swap::for_mission(store, mission, think::with_no_window(&Current::read(store, &preferences, "en-US", &mut Vec::new())));
    if choices.app.is_connected() { Ok(choices) } else { Err("no model is picked that can be asked now: pick one on the page Models".into()) }
}

fn whole(home: &str, folder: &str) -> Result<String, String> {
    Ok(host::computers_home(home)?.join(folder).to_string_lossy().into_owned())
}

/// What a command of an agent is held to: the folder it works in, or its copy of that, and a place for what is
/// temporary, which is the last. What git keeps there is not theirs to change.
fn held(record: &Mission, whole: &str) -> Value {
    let temporary = whole.strip_suffix("/own").map_or_else(|| format!("{}.copies/.temporary", main_of(whole)), |copy| format!("{copy}/tmp"));
    json!({ "writes": [whole, temporary], "keeps_git": true, "network": record.may.fetch })
}

/// The code itself joins a copy with the folder and keeps the step, so it writes in all of them.
fn held_by_code(whole: &str) -> Value {
    let main = main_of(whole);
    json!({ "writes": [main, format!("{main}.copies")], "network": false })
}

/// The question with this number, as long as somebody waits for its answer: a yes that comes later would be for nobody.
struct Waits<'a>(&'a Here, usize);

impl Drop for Waits<'_> {
    fn drop(&mut self) {
        // (A mission that was forgotten meanwhile asks nothing.)
        let _ = mission::change(&self.0.files, &self.0.mission, |mission| {
            let question = mission.asked.get_mut(self.1).filter(|question| question.answer.is_none());
            Ok(question.into_iter().for_each(|question| question.answer = Some(mission::NO_LONGER.into())))
        });
    }
}

impl Here {
    /// The desk its agents ask. Each wish is done on a thread of its own, so that one long command holds up nobody.
    fn desk(&self, record: &Mission) -> Result<chat::Desk, String> {
        let (desk, mut wishes) = chat::desk::desk();
        let known = host::computer(&self.home)?;
        let is_held = record.may.folder && self.can_hold;
        let has = match is_held {
            true => "on the person's own computer, with sh. A command is held to your folder: it writes nowhere else ($TMPDIR is for what is temporary, not /tmp), reads nothing of theirs, and asks nobody. What it leaves running ends with it: terminal.start is for what goes on, on $PORT.".to_string(),
            false => known.has.clone(),
        };
        desk.works_in(Machines { chosen: Machine::Computer, computer: Ok(chat::Known { has, ..known }), asks: !is_held, ..Machines::default() });
        let here = self.clone();
        let takes = move || {
            while let Ok(Request { wish, mut answer, .. }) = pollster::block_on(wishes.recv()) {
                let here = here.clone();
                std::thread::spawn(move || {
                    let came = pollster::block_on(here.does(&wish, &mut answer));
                    answer.give(came.map(Said::from));
                });
            }
        };
        std::thread::Builder::new().name("what a mission asks".into()).spawn(takes).map_err(|problem| format!("no thread for its work: {problem}"))?;
        Ok(desk)
    }

    async fn does(&self, wish: &Wish, answer: &mut Answer) -> Result<String, String> {
        match wish {
            Wish::Work(Machine::Computer, work) => self.works(work, answer).await,
            Wish::Work(Machine::Sandbox, _) => Err("a mission works on this computer, and in no sandbox".into()),
            Wish::Env(_) => Err("a mission works in its own folder alone".into()),
            Wish::Viewport | Wish::WholePage { .. } => Err("a picture of the app needs its window, and this goes on without one: look at what you made with preview".into()),
            Wish::Own { tool, with, by } => {
                let ready = |allowed| crate::desk::of_the_persons(state::open(&self.state)?.as_ref(), json!({ "tool": tool, "with": with }), by.clone(), allowed).into_ready();
                let ready = match ready(None)? {
                    Ok(ready) => ready,
                    Err(shown) if answer.or_let_go(self.may(&shown, by.rsplit('.').next().unwrap_or(by))).await.ok_or(LET_GO)?? => ready(Some(true))?.map_err(|_| "it asks again")?,
                    Err(_) => return Err(REFUSED.into()),
                };
                crate::desk::runs(ready, by.clone(), answer).await
            }
            wish => {
                let store = state::open(&self.state)?;
                match crate::desk::in_store(store.as_ref(), wish, None) {
                    Came::Said(said) => said,
                    _ => Err("this changes the app itself, which waits for the person's yes in its window: ask(…) them for it".into()),
                }
            }
        }
    }

    async fn works(&self, work: &Work, answer: &mut Answer) -> Result<String, String> {
        let Some((what, mut given)) = crate::sessions::work::asked(work)? else { return Ok("this computer: it is ready".into()) };
        let record = mission::mission(&self.files, &self.mission).map_err(|problem| problem.to_string())?;
        // Nobody can be anywhere else: not by a folder's name, nor by a copy's.
        let main = whole(&self.home, &record.folder)?;
        let is_its = work.folder() == main || work.folder().starts_with(&format!("{main}.copies/")) && !work.folder().contains("..");
        if !is_its {
            return Err(format!("{}: this is not the mission's folder", work.folder()));
        }
        // (An agent's command, by who it is; the code's own work with copies is the code's.)
        let command = match work {
            Work::Run { command, .. } | Work::Start { command, .. } => Some(command),
            _ => None,
        };
        if what == "run" || what == "start" {
            if self.can_hold && (record.may.folder || command.is_none()) {
                given["held"] = if command.is_none() || answer_by(work) == "code" { held_by_code(work.folder()) } else { held(&record, work.folder()) };
            } else if let Some(command) = command
                && !answer.or_let_go(self.may(command, answer_by(work))).await.ok_or(LET_GO)??
            {
                return Err(REFUSED.into());
            }
        }
        let closed = self.state.clone();
        let came = answer.or_let_go(host::on_this_computer(&self.home, Some(&closed), what, &given.to_string())).await.ok_or(LET_GO)??;
        let read: Value = serde_json::from_str(&came).map_err(|problem| format!("its answer could not be read: {problem}"))?;
        let words = read["words"].as_str().unwrap_or_default();
        match (read["failed"].as_bool(), work) {
            (Some(true), _) => Err(format!("this computer: {words}")),
            (_, Work::Look { .. } | Work::Runs { .. } | Work::Preview { .. } | Work::Press { .. } | Work::Fill { .. }) => Ok(came),
            _ => Ok(format!("this computer: {words}")),
        }
    }

    /// Asks the person for this command, and waits as long as they take, or until the mission is stopped or the app ends.
    async fn may(&self, command: &str, by: &str) -> Result<bool, String> {
        let shown = crate::sessions::work::told_whole(command);
        let n = mission::change(&self.files, &self.mission, |mission| {
            if mission.is_stopped() {
                return Err(NOT_ASKED.into());
            }
            mission.asked.push(Question { from: by.into(), what: format!("May this run on your computer? {shown}"), answers: vec!["yes".into(), "no".into()], command: Some(command.into()), ..Question::default() });
            Ok(mission.asked.len() - 1)
        });
        let n = n.map_err(|problem| problem.to_string())?;
        let _waits = Waits(self, n);
        loop {
            let seen = mission::news();
            let record = mission::mission(&self.files, &self.mission).map_err(|problem| problem.to_string())?;
            match record.asked.get(n).and_then(|question| question.answer.as_deref()) {
                Some("yes") => return Ok(true),
                Some("no") => return Ok(false),
                Some(_) => return Err(NOT_ASKED.into()),
                None => self.stop.or_stopped(Box::pin(mission::after(seen))).await.ok_or(LET_GO)?,
            }
        }
    }

    fn asks(&self, what: &str, given: Value) -> Result<String, String> {
        on_the_computer(&self.state, &self.home, what, given)
    }
}

fn answer_by(work: &Work) -> &str {
    match work {
        Work::Run { by, .. } | Work::Start { by, .. } => by.split_once('.').map_or(by, |(_, name)| name),
        _ => "",
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::store::Files;

    /// A state folder and a folder for what is made, both of the test's own, with one mission.
    struct Trial {
        root: PathBuf,
        store: Files,
        files: Arc<dyn engine::Store>,
        missions: Missions,
        name: String,
    }

    impl Drop for Trial {
        fn drop(&mut self) {
            self.missions.stop_all();
            let _ = std::fs::remove_dir_all(&self.root); // the system empties its own folder in the end
        }
    }

    fn trial(name: &str, folder: bool) -> Trial {
        let root = std::env::temp_dir().join(format!("dry-mission-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let state = root.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let store = Files::new(&state);
        place::set(&store, Some("computer"), None, root.join("home").to_str(), None).unwrap();
        let files = store.agents().unwrap();
        let may = mission::May { folder, ..mission::May::default() };
        let name = mission::begin(&files, &format!("{name}: a list of books"), None, may, Vec::new(), None).unwrap().name;
        let missions = Missions::new(&state, std::sync::mpsc::channel().0);
        Trial { root, store, files, missions, name }
    }

    impl Trial {
        fn now(&self) -> Mission {
            mission::mission(&self.files, &self.name).unwrap()
        }

        fn folder(&self) -> String {
            whole(self.root.join("home").to_str().unwrap(), &self.now().folder).unwrap()
        }

        /// What one of its agents hears of this work, on a thread of its own.
        fn asks(&self, work: Work) -> JoinHandle<Result<String, String>> {
            let record = self.now();
            let desk = self.missions.here(&record, &self.files, &self.store).unwrap();
            let desk = Here { can_hold: true, ..desk }.desk(&record).unwrap();
            std::thread::spawn(move || pollster::block_on(desk.ask(Wish::Work(Machine::Computer, work))).map(|said| said.words))
        }

        fn run(&self, command: &str) -> Work {
            Work::Run { folder: self.folder(), command: command.into(), by: format!("{}.worker", self.name) }
        }
    }

    fn until(what: &str, mut is_so: impl FnMut() -> bool) {
        let began = Instant::now();
        while !is_so() {
            assert!(began.elapsed() < Duration::from_secs(20), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn with_no_model_to_ask_it_stops_and_says_why_and_does_not_begin_again_by_itself() {
        let mut trial = trial("no-model", true);
        assert_eq!(trial.missions.keep_up(&trial.store), [""; 0]);
        let State::Stopped(why) = trial.now().state else { panic!("{:?}", trial.now().state) };
        assert!(why.contains("no model is picked"), "{why}");
        trial.missions.keep_up(&trial.store);
        assert_eq!((trial.missions.running(), trial.now().state), (0, State::Stopped(why)));
    }

    /// The host ended before it had ended what a stopped mission ran: the next one does, and says no longer that it ends.
    #[test]
    fn what_a_stopped_mission_ran_is_ended_by_the_next_host() {
        let mut trial = trial("ending", true);
        let (state, home) = (trial.root.join("state"), trial.root.join("home").to_string_lossy().to_string());
        std::fs::create_dir_all(trial.folder()).unwrap();
        on_the_computer(&state, &home, "start", json!({ "folder": trial.folder(), "name": "web", "command": "sleep 60" })).unwrap();
        mission::stop(&trial.files, &trial.name, "").unwrap();
        assert!(trial.now().is_ending);
        assert_eq!(trial.missions.keep_up(&trial.store), [""; 0]);
        assert!(!trial.now().is_ending && !runs(&state, &home, &trial.now()).unwrap().iter().any(|run| run.state == "running"));
    }

    /// Each agent names the folder it works in, so what it names is looked at before anything is done there.
    #[test]
    fn nobody_works_outside_the_missions_folder_and_its_copies() {
        let trial = trial("outside", true);
        let (folder, home) = (trial.folder(), trial.root.join("home"));
        let writes = |folder: String| trial.asks(Work::Write { folder, path: "a.txt".into(), text: "x".into() }).join().unwrap();
        for other in [home.join("other").to_string_lossy().to_string(), format!("{folder}-2"), format!("{folder}.copies/../../other")] {
            assert!(writes(other.clone()).unwrap_err().contains("not the mission's folder"), "{other}");
        }
        assert!(!home.join("other").exists());
        writes(folder.clone()).unwrap();
        assert!(Path::new(&folder).join("a.txt").exists());
        // Nor by a command: the system holds it there.
        let _ = trial.asks(trial.run("echo x > ../beside.txt")).join().unwrap();
        assert!(!Path::new(&folder).parent().unwrap().join("beside.txt").exists());
        // One in a copy writes there alone, and one in the folder in no copy; the code joins the two.
        let copy = format!("{folder}.copies/w1/own");
        std::fs::create_dir_all(&copy).unwrap();
        let runs = |folder: &str, by: &str, command: &str| trial.asks(Work::Run { folder: folder.into(), command: command.into(), by: format!("{}.{by}", trial.name) }).join().unwrap();
        for (at, by, to) in [(&copy, "w1", format!("{folder}/w.txt")), (&copy, "w1", format!("{folder}.copies/w1/from.txt")), (&folder, "l1", format!("{copy}/l.txt"))] {
            let _ = runs(at, by, &format!("echo x > '{to}'"));
            assert!(!Path::new(&to).exists(), "{by} wrote {to}");
        }
        assert!(runs(&copy, "w1", "echo x > w.txt && echo y > $TMPDIR/y && echo well").unwrap().contains("well"));
        runs(&folder, "code", &format!("cp '{copy}/w.txt' w.txt && git init -q")).unwrap();
        assert!(Path::new(&folder).join("w.txt").exists());
        let _ = runs(&folder, "l1", "echo x > .git/hooks/post-commit");
        assert!(!Path::new(&folder).join(".git/hooks/post-commit").exists());
    }

    /// The page names what is to be ended and where: only what this mission started itself is.
    #[test]
    fn a_press_ends_what_the_mission_runs_and_nothing_that_runs_elsewhere() {
        let trial = trial("ends", true);
        let (state, home) = (trial.root.join("state"), trial.root.join("home").to_string_lossy().to_string());
        let other = format!("{home}/other");
        for folder in [&trial.folder(), &other] {
            std::fs::create_dir_all(folder).unwrap();
            on_the_computer(&state, &home, "start", json!({ "folder": folder, "name": "web", "command": "sleep 60" })).unwrap();
        }
        let runs_there = || serde_json::from_str::<Runs>(&on_the_computer(&state, &home, "runs", json!({ "folder": other })).unwrap()).unwrap().runs.iter().any(|run| run.state == "running");
        let ends = |name: &str, folder: &str| stop_run(&state, &home, &trial.now(), name, folder);
        assert!(ends("web", &other).unwrap_err().contains("runs nothing by that name") && runs_there());
        assert!(ends("wob", &trial.folder()).is_err());
        ends("web", &trial.folder()).unwrap();
        assert!(!runs(&state, &home, &trial.now()).unwrap().iter().any(|run| run.state == "running") && runs_there());
        on_the_computer(&state, &home, "stop", json!({ "folder": other, "name": "web" })).unwrap();
    }

    /// Without the person's yes for the folder a command stands there as a question, and is run by a yes alone.
    #[test]
    fn a_command_without_the_yes_for_the_folder_waits_for_the_persons() {
        let trial = trial("asks", false);
        std::fs::create_dir_all(trial.folder()).unwrap();
        let made = || Path::new(&trial.folder()).join("made").exists();
        for (n, answer) in ["no", "yes"].into_iter().enumerate() {
            let waits = trial.asks(trial.run("touch made"));
            until("it is asked", || trial.now().asked.len() == n + 1);
            let question = trial.now().asked[n].clone();
            assert_eq!((question.command.as_deref(), question.from.as_str(), question.is_open(), made()), (Some("touch made"), "worker", true, false));
            mission::answer(&trial.files, &trial.name, n, answer).unwrap();
            let came = waits.join().unwrap();
            assert_eq!((came.is_ok(), made()), (answer == "yes", answer == "yes"), "{came:?}");
        }
    }

    /// Each agent says what stands for it here, one after another; whoever has nothing left never answers.
    struct Script(Mutex<Vec<(&'static str, Vec<&'static str>)>>);

    impl engine::Inference for Script {
        fn ask<'a>(&'a self, prompt: &'a str, _: Option<&'a engine::inference::Picture>) -> engine::inference::Asked<'a, Result<String, engine::Error>> {
            let mut every = self.0.lock().unwrap();
            let next = every.iter_mut().find(|(who, _)| prompt.contains(who)).filter(|(_, says)| !says.is_empty()).map(|(_, says)| says.remove(0));
            Box::pin(async move {
                match next {
                    Some(act) => Ok(format!("think [x]\nact [{act}]")),
                    None => std::future::pending().await,
                }
            })
        }

        fn about(&self) -> Vec<(String, String)> {
            Vec::new()
        }
    }

    impl Trial {
        /// Works on it as the host does where this computer holds nothing, with a script in place of each model.
        fn goes(&self, says: Vec<(&'static str, Vec<&'static str>)>) -> (Stop, JoinHandle<Rest>) {
            let (record, stop, script) = (self.now(), Stop::default(), Arc::new(Script(Mutex::new(says))));
            let here = self.missions.here(&record, &self.files, &self.store).unwrap();
            let desk = Here { can_hold: false, stop: stop.clone(), ..here }.desk(&record).unwrap();
            let toolbox = chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &desk);
            let calls = chat::mission::run::may_call(&self.files, &toolbox);
            mission::change(&self.files, &self.name, |mission| Ok(mission.calls = calls)).unwrap();
            let clock = Arc::new(|long| -> engine::inference::Asked<'static, ()> { Box::pin(slept(long)) });
            let hands = Hands { stop: stop.clone(), asking: Arc::new(move |_, _| script.clone() as Arc<dyn engine::Inference>), ..Hands::new(self.files.clone(), desk, toolbox, Choices::only(chat::Settings::default()), clock) };
            let name = self.name.clone();
            (stop, std::thread::spawn(move || pollster::block_on(hands.go(&name)).unwrap()))
        }

        fn is_asked(&self, what: &str) -> bool {
            self.now().open_questions().any(|(_, question)| question.command.as_deref().is_some_and(|command| command.contains(what)))
        }

        /// Says yes to each command until this one is asked for.
        fn yes_until(&self, what: &str) {
            until(what, || {
                let open = self.now().open_questions().map(|(n, question)| (n, question.command.clone().unwrap_or_default())).next();
                match open {
                    Some((_, command)) if command.contains(what) => return true,
                    Some((n, _)) => mission::answer(&self.files, &self.name, n, "yes").unwrap(),
                    None => {}
                }
                false
            });
        }
    }

    /// The code's own first command waits for a yes, and nobody gives it: a stop, and the end of the app, wait for no answer.
    #[test]
    fn a_stop_ends_at_once_though_the_first_command_of_the_code_waits_for_a_yes() {
        let trial = trial("stop-first", true);
        let ends = |goes: JoinHandle<Rest>| {
            until("it ends with nobody's answer", || goes.is_finished());
            goes.join().unwrap()
        };
        let (_, goes) = trial.goes(Vec::new());
        until("git is asked for", || trial.is_asked("git init"));
        mission::stop(&trial.files, &trial.name, "").unwrap();
        assert_eq!((ends(goes), trial.now().is_ending, trial.now().open_questions().count(), trial.now().used().0), (Rest::Stopped, false, 0, 0));
        // It goes on, and asks for that anew. Now the app ends.
        mission::go_on(&trial.files, &trial.name).unwrap();
        let (stop, goes) = trial.goes(Vec::new());
        until("git is asked for again", || trial.is_asked("git init"));
        stop.now();
        mission::happened();
        assert_eq!(ends(goes), Rest::LetGo);
    }

    /// The same where a proof, or what is made of it, waits for a yes: nobody counts as stuck or done by that, and it goes on from there.
    #[test]
    fn a_stop_while_a_proof_or_a_step_waits_for_a_yes_ends_at_once_and_blames_nobody() {
        for (name, when, waits) in [("stop-proof", "ran(test -f a.txt)", "test -f a.txt"), ("stop-step", "holds(a.txt): one", "git add")] {
            let trial = trial(name, true);
            mission::change(&trial.files, &trial.name, |mission| Ok(mission.paper.ideas = chat::mission::list::read(&format!("- [.] 1. a\n  - seen when: {when}")))).unwrap();
            let says = || vec![("You see to the person's mission", vec!["agent.make(l1, Feature one., lead, 1)", "reply(at work)"]), ("Feature one.", vec!["files.write(a.txt, one)", "reply(It is there.)"])];
            let (_, goes) = trial.goes(says());
            trial.yes_until(waits);
            mission::stop(&trial.files, &trial.name, "").unwrap();
            until(&format!("{name}: it ends with nobody's answer"), || goes.is_finished());
            let now = trial.now();
            let lead = now.agent("l1").unwrap();
            assert_eq!((goes.join().unwrap(), now.is_ending, lead.stands, lead.back), (Rest::Stopped, false, chat::mission::Stands::AtWork, 0), "{name}: {}", lead.came);
            // It goes on, and the same is asked, and with a yes it is made.
            mission::go_on(&trial.files, &trial.name).unwrap();
            let (stop, goes) = trial.goes(vec![("You see to the person's mission", Vec::new()), ("Feature one.", vec!["reply(It is there.)"])]);
            until(&format!("{name}: it is made"), || {
                trial.now().open_questions().map(|(n, _)| n).collect::<Vec<_>>().into_iter().for_each(|n| mission::answer(&trial.files, &trial.name, n, "yes").unwrap());
                trial.now().agent("l1").unwrap().stands == chat::mission::Stands::Done
            });
            stop.now();
            mission::happened();
            goes.join().unwrap();
        }
    }

    /// An agent is ended by its maker while the code asks for a yes to keep its step: nobody is asked any more, and what it
    /// made in a copy is not in the folder.
    #[test]
    fn a_step_that_waits_for_a_yes_is_let_go_of_as_its_agent_is_ended() {
        for (name, is_apart) in [("end-lead", false), ("end-worker", true)] {
            let trial = trial(name, true);
            let ideas = |mission: &mut Mission, who: &str| {
                let list = chat::mission::list::read("- [.] 1. a\n  - seen when: holds(a.txt): one");
                Ok(if who == "l1" { mission.paper.ideas = list } else { mission.agent_mut("l1")?.pad = list })
            };
            let who = if is_apart { "w1" } else { "l1" };
            mission::change(&trial.files, &trial.name, |mission| ideas(mission, "l1")).unwrap();
            let makes = vec!["files.write(a.txt, one)", "reply(It is there.)"];
            let lead = if is_apart { vec!["pad.write(\"- [.] 1. a\n  - seen when: holds(a.txt): one\"), agent.make(w1, First hand., worker, 1)", "reply(at work)"] } else { makes.clone() };
            let (stop, goes) = trial.goes(vec![("You see to the person's mission", vec!["agent.make(l1, Feature one., lead, 1)", "reply(at work)"]), ("Feature one.", lead), ("First hand.", makes)]);
            trial.yes_until("git add");
            // (What `agent.stop` does to the record.)
            mission::change(&trial.files, &trial.name, |mission| Ok(mission.agent_mut(who)?.stands = chat::mission::Stands::Stopped)).unwrap();
            until(&format!("{name}: nobody is asked"), || !trial.is_asked("git add"));
            let is_there = || Path::new(&trial.folder()).join("a.txt").exists();
            if is_apart {
                until("its work is out again", || !is_there());
            }
            assert!(!trial.now().asked.iter().any(|question| question.command.as_deref().is_some_and(|command| command.contains("git add")) && question.answer.as_deref() == Some("yes")));
            let log = std::process::Command::new("git").args(["-C", &trial.folder(), "log", "--oneline"]).output().unwrap();
            assert!(!log.status.success(), "{name}: nothing was kept: {}", String::from_utf8_lossy(&log.stdout));
            stop.now();
            mission::happened();
            goes.join().unwrap();
        }
    }

    /// A command whose call was cut off, by a direction that is to be heard at once, asks nobody any more.
    #[test]
    fn a_question_goes_with_whoever_waited_for_its_answer() {
        let trial = trial("cut-off", false);
        std::fs::create_dir_all(trial.folder()).unwrap();
        let record = trial.now();
        let desk = trial.missions.here(&record, &trial.files, &trial.store).unwrap().desk(&record).unwrap();
        let mut asked = Box::pin(desk.ask(Wish::Work(Machine::Computer, trial.run("touch made"))));
        until("it is asked", || {
            let is_open = pollster::block_on(std::future::poll_fn(|cx| std::task::Poll::Ready(asked.as_mut().poll(cx).is_pending())));
            assert!(is_open);
            trial.is_asked("touch made")
        });
        drop(asked);
        until("nobody is asked", || trial.now().open_questions().count() == 0);
        assert!(mission::answer(&trial.files, &trial.name, 0, "yes").is_err() && !Path::new(&trial.folder()).join("made").exists());
    }

    /// Why each command waits is in the mission before the first is asked for; once it is mended, the next beginning knows.
    #[test]
    fn a_computer_that_holds_nothing_is_told_of_once_and_looked_at_anew_as_a_mission_begins() {
        let mut trial = trial("cannot-hold", true);
        // (No model answers there: a program that is on no computer.)
        let begins = |trial: &mut Trial, why: fn() -> Option<String>| {
            trial.missions.cannot_hold = why;
            let _ = mission::go_on(&trial.files, &trial.name);
            let record = trial.now();
            let _ = trial.missions.begin(&record, &trial.files.clone(), &trial.store);
            trial.now().cannot_hold
        };
        assert_eq!(begins(&mut trial, || Some("bwrap is there, and the system refuses it.".into())), "bwrap is there, and the system refuses it.");
        assert_eq!(begins(&mut trial, || None), "");
        // Who wants to be asked for each command has nothing to be told.
        mission::change(&trial.files, &trial.name, |mission| Ok(mission.may.folder = false)).unwrap();
        assert_eq!(begins(&mut trial, || Some("no".into())), "");
    }

    /// What was made runs while the person wants to see it, and the port it is seen at stands in the record as long.
    #[test]
    fn what_was_made_is_started_to_be_seen_and_ended_again() {
        let mut trial = trial("opens", true);
        std::fs::create_dir_all(trial.folder()).unwrap();
        mission::change(&trial.files, &trial.name, |mission| {
            (mission.state, mission.opens, mission.is_open) = (State::Waits("nothing left".into()), "exec python3 -m http.server $PORT --bind 127.0.0.1".into(), true);
            Ok(())
        })
        .unwrap();
        assert_eq!(trial.missions.keep_up(&trial.store), [""; 0]);
        let port = trial.now().port.expect("it has a port");
        let answers = || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
        until("it answers", answers);
        // (Closed, opened and closed before anybody looked: it runs all the same.)
        for is_open in [false, true, false] {
            mission::show(&trial.files, &trial.name, is_open).unwrap();
        }
        assert_eq!(trial.missions.keep_up(&trial.store), [""; 0]);
        until("it ended", || !answers());
        assert_eq!((trial.now().port, trial.now().is_closing), (None, false));
        // What does not run has nothing to end.
        mission::show(&trial.files, &trial.name, false).unwrap();
        assert!(!trial.now().is_closing);
    }
}
