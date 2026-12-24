//! environments.rs: the places an agent has to work in: the one it began in, `main`, and the ones it made
//! (`env.create`). Each has a folder of its own; on a computer a second sandbox is a machine of its own too.
//!
//! ```text
//!   env.create(two, sandbox)  ─► written down ─► the agent's file names it ─► its first command starts it
//!   env.create(two, computer) ─► do the settings let agents ask? ─no─► a sentence
//!                                   │ yes
//!                                   ▼
//!                                the person: yes? ─no─► a sentence
//!                                   │ yes
//!                                   └─► as above; each command there still waits for a yes, as they chose
//! ```
//!
//! Nothing here starts, stops or removes a machine: a command starts one (`sandbox.rs`), and to stop or
//! remove one is the person's, on the server page.

use std::collections::BTreeMap;

use chat::env::{At, Env, Moved};
use chat::{Machine, Machines};
use gpui::AsyncApp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{Stands, act, waiting};
use crate::sessions::{documents, machine};
use crate::desk::Question;
use crate::place;
use crate::store::Store;
use crate::{have_kept, host, with_store};

/// Where they are written down, in the app's state.
const ENVIRONMENTS: &str = "environments.json";
/// The one an agent has before it makes any.
const MAIN: &str = "main";
/// The most one agent makes. A sandbox of its own has a disk of its own.
const MOST: usize = 5;
/// The folders of one name that are looked at before another name is asked for.
const MOST_FOLDERS: usize = 50;
const REFUSED: &str = "The person said no: nothing was made, and you work where you did. Go on without it, or ask them what they want instead.";
const NOT_ALLOWED: &str = "The settings do not let an agent ask for this computer. Only the person can allow it, in Settings, Permissions: tell them what you need it for.";

/// By the agent's name.
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
struct Kept(BTreeMap<String, Of>);

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Of {
    /// What the agent's file said of its place and folder before it made one.
    main: Lines,
    made: Vec<Made>,
}

/// Two lines of an agent's file; none where it says nothing.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Lines {
    place: Option<String>,
    folder: Option<String>,
    /// Nobody has looked yet whether that folder is free.
    new_folder: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Made {
    name: String,
    /// `sandbox` or `computer`.
    kind: String,
    /// From the home folder of its machine: `env/ada/two`.
    folder: String,
    /// The machine of its own, once a command needed it.
    #[serde(default)]
    pub instance: Option<String>,
}

fn kept(store: &dyn Store) -> Result<Kept, String> {
    let Some(bytes) = store.read_bytes(ENVIRONMENTS)? else { return Ok(Kept::default()) };
    serde_json::from_slice(&bytes).map_err(|problem| format!("{ENVIRONMENTS}, where the agents' environments are written down, cannot be read: {problem}"))
}

fn keep(store: &dyn Store, kept: &Kept) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(kept).map_err(|problem| problem.to_string())?;
    store.write_bytes(ENVIRONMENTS, &bytes)
}

fn whole(home: &str, folder: &str) -> String {
    format!("{}/{folder}", home.trim_end_matches('/'))
}

/// The one this folder of the sandbox is of; none for a folder of `main`.
pub fn in_sandbox(store: &dyn Store, folder: &str) -> Result<Option<Made>, String> {
    let Ok(known) = host::sandbox() else { return Ok(None) };
    let is_it = |made: &Made| made.kind == Machine::Sandbox.name() && whole(&known.home, &made.folder) == folder;
    Ok(kept(store)?.0.into_values().flat_map(|of| of.made).find(is_it))
}

/// Its machine is this one from now on.
pub fn has_machine(store: &dyn Store, folder: &str, instance: &str) -> Result<(), String> {
    let (mut kept, home) = (kept(store)?, host::sandbox()?.home);
    for made in kept.0.values_mut().flat_map(|of| &mut of.made).filter(|made| made.kind == Machine::Sandbox.name() && whole(&home, &made.folder) == folder) {
        made.instance = Some(instance.to_string());
    }
    keep(store, &kept)
}

/// The machines that belong to one of these, or did until its agent was deleted: no agent of `main` works
/// in them. (Of a document that cannot be read none is known, and the work in it says so.)
pub fn machines_of_their_own(store: &dyn Store) -> Vec<String> {
    let of_agents = kept(store).unwrap_or_default().0.into_values().flat_map(|of| of.made).filter_map(|made| made.instance);
    let left = documents::all(store, &mut Vec::new()).into_iter().map(|session| session.id).filter(|id| machine::read(store, id).left);
    of_agents.chain(left).collect()
}

/// An agent works on this computer in one it made only as long as the settings let it ask for one.
pub fn may_work_here(store: &dyn Store, home: &str, folder: &str) -> Result<(), String> {
    let is_it = |made: Made| made.kind == Machine::Computer.name() && whole(home, &made.folder) == folder;
    let is_made = kept(store)?.0.into_values().flat_map(|of| of.made).any(is_it);
    if is_made && !place::wish(store)?.may_ask() { Err(NOT_ALLOWED.to_string()) } else { Ok(()) }
}

/// The agent is gone, and what is written down of it: another of its name begins with none. The machines
/// it had stay, with its files, until the person removes them on the server page.
pub fn forget(store: &dyn Store, agents: &[String]) -> Result<(), String> {
    let mut kept = kept(store)?;
    let gone: Vec<Of> = agents.iter().filter_map(|agent| kept.0.remove(agent)).collect();
    if gone.is_empty() {
        return Ok(());
    }
    // Marked first: were the rest not kept, they would still be known as its own.
    for id in gone.iter().flat_map(|of| &of.made).filter_map(|made| made.instance.as_deref()) {
        // (The person may have removed it before.)
        if documents::read(store, id).is_ok() {
            machine::write(store, id, &machine::Machine { left: true, ..machine::read(store, id) })?;
        }
    }
    keep(store, &kept)
}

/// Do what an agent asked of its environments. `ask` shows the person a question and waits for their answer.
pub async fn does(env: &Env, ask: impl AsyncFnOnce(Question, &mut AsyncApp) -> bool, cx: &mut AsyncApp) -> Result<String, String> {
    match env {
        Env::List { at } => list(at, cx).await,
        Env::Create { at, name, kind } => create(at, name, *kind, ask, cx).await,
    }
}

/// One environment, as it is told.
struct Told {
    name: String,
    kind: Machine,
    folder: String,
}

/// It works in none that it made.
fn is_in_main(at: &At, of: &Of) -> bool {
    of.made.iter().all(|made| made.kind != at.machine.name() || made.folder != at.folder)
}

fn every(at: &At, of: &Of, machines: &Machines) -> Result<Vec<Told>, String> {
    // (While it works in another, its first folder is the one its file named, or has when it names none.)
    let main = match is_in_main(at, of) {
        true => Told { name: MAIN.into(), kind: at.machine, folder: at.folder.clone() },
        false => Told { name: MAIN.into(), kind: main_kind(&of.main, machines)?, folder: of.main.folder.clone().unwrap_or_else(|| chat::env::own_folder(&at.agent)) },
    };
    let made = of.made.iter().map(|made| Ok(Told { name: made.name.clone(), kind: Machine::named(&made.kind)?, folder: made.folder.clone() }));
    std::iter::once(Ok(main)).chain(made).collect()
}

fn main_kind(main: &Lines, machines: &Machines) -> Result<Machine, String> {
    main.place.as_deref().map_or_else(|| Ok(machines.for_all()), Machine::named)
}

async fn list(at: &At, cx: &mut AsyncApp) -> Result<String, String> {
    let (of, machines, may_ask) = cx.update(|cx| {
        with_store(cx, |store| Ok::<_, String>((kept(store)?.0.remove(&at.agent).unwrap_or_default(), place::machines(store), place::wish(store)?.may_ask())))
    })??;
    let mut said = Vec::new();
    for one in every(at, &of, &machines)? {
        let is_here = one.kind == at.machine && one.folder == at.folder;
        let here = if is_here { "; you work here" } else { "" };
        let known = match machines.known(one.kind) {
            Ok(known) => known,
            Err(why) => {
                said.push(format!("{}: {}, not here: {why}{here}", one.name, one.kind.name()));
                continue;
            }
        };
        let folder = whole(&known.home, &one.folder);
        let stands = cx.update(|cx| super::stands(one.kind, &folder, cx));
        let runs = if stands.is_there() { runs(one.kind, &folder, cx).await } else { "nothing runs".to_string() };
        said.push(format!("{}: {}, {}, folder {folder}; {runs}{here}", one.name, one.kind.name(), told(&stands)));
    }
    said.push("Kinds:".to_string());
    for kind in Machine::EVERY {
        said.push(match (machines.known(kind), kind) {
            (Err(why), _) => format!("- {}: none here: {why}", kind.name()),
            (Ok(_), Machine::Computer) if !may_ask => format!("- computer: not for you. {NOT_ALLOWED}"),
            (Ok(known), Machine::Computer) => format!("- computer: the person is asked each time. Commands run {}", known.has),
            (Ok(known), Machine::Sandbox) => format!("- sandbox: nobody is asked. Commands run {}{}", known.has, if host::ONE_INSTANCE { " There is one machine, so another sandbox is another folder in it." } else { "" }),
        });
    }
    Ok(said.join("\n"))
}

fn told(stands: &Stands) -> String {
    match stands {
        Stands::Runs(_) => "running".to_string(),
        Stands::Here => "ready".to_string(),
        Stands::Starting => "starting".to_string(),
        Stands::None => "not started (your first command starts it)".to_string(),
        Stands::InAnotherTab(_) => "running in another tab, which only the person can take it from".to_string(),
        Stands::Stopped(why) => format!("stopped{} (your next command starts it)", why.as_ref().map_or(String::new(), |why| format!(": {why}"))),
        Stands::Nowhere(why) => format!("not here: {why}"),
    }
}

/// What goes on in this folder, by name.
async fn runs(kind: Machine, folder: &str, cx: &mut AsyncApp) -> String {
    let came = match act(kind, folder, "runs", json!({}), cx).await {
        Ok(came) => came,
        Err(problem) => return format!("what runs is not known: {problem}"),
    };
    let named: Vec<String> = came["runs"].as_array().into_iter().flatten().map(|run| format!("{} ({})", run["name"].as_str().unwrap_or_default(), run["state"].as_str().unwrap_or_default())).collect();
    if named.is_empty() { "nothing runs".to_string() } else { format!("runs {}", named.join(", ")) }
}

async fn create(at: &At, name: &str, kind: Machine, ask: impl AsyncFnOnce(Question, &mut AsyncApp) -> bool, cx: &mut AsyncApp) -> Result<String, String> {
    let (mut of, machines, may_ask) = cx.update(|cx| {
        with_store(cx, |store| Ok::<_, String>((kept(store)?.0.remove(&at.agent).unwrap_or_default(), place::machines(store), place::wish(store)?.may_ask())))
    })??;
    let known = machines.known(kind).clone()?;
    if is_in_main(at, &of) {
        of.main = Lines { place: at.place.clone(), folder: at.named.clone(), new_folder: at.new_folder };
    }
    let there = every(at, &of, &machines)?.into_iter().find(|one| one.name == name);
    if let Some(other) = there.as_ref().filter(|one| one.kind != kind) {
        return Err(format!("{name} is a {}: create({name}, {}) goes back to it, and a {} needs another name", other.kind.name(), other.kind.name(), kind.name()));
    }
    if there.is_none() && of.made.len() >= MOST {
        return Err(format!("you made {MOST} already, which is the most: create({}, {}) goes back to one", of.made[0].name, of.made[0].kind));
    }
    if kind == Machine::Computer {
        if !may_ask {
            return Err(NOT_ALLOWED.to_string());
        }
        if !ask(question(at, name, there.as_ref().map(|one| whole(&known.home, &one.folder))), cx).await {
            return Err(REFUSED.to_string());
        }
    }
    let (lines, folder, is_new) = match &there {
        Some(main) if main.name == MAIN => (of.main.clone(), main.folder.clone(), false),
        Some(made) => (its_own(kind, &made.folder), made.folder.clone(), false),
        None => {
            let folder = free(at, name, kind, &known.home, cx).await?;
            if kind == Machine::Sandbox {
                cx.update(|cx| with_store(cx, |store| waiting::is_empty(store, &whole(&known.home, &folder))))??;
            }
            of.made.push(Made { name: name.to_string(), kind: kind.name().into(), folder: folder.clone(), instance: None });
            (its_own(kind, &folder), folder, true)
        }
    };
    cx.update(|cx| {
        with_store(cx, |store| {
            let mut kept = kept(store)?;
            kept.0.insert(at.agent.clone(), of);
            keep(store, &kept)
        })??;
        have_kept(cx);
        Ok::<_, String>(())
    })?;
    let what = if is_new { format!("made {name}, a {}", kind.name()) } else { format!("back in {name}, a {}", kind.name()) };
    let machine = match kind {
        Machine::Sandbox if host::ONE_INSTANCE => " This app keeps one machine, so it is the one you know, with this folder for this environment.",
        Machine::Sandbox => " Its machine starts with your first command there.",
        Machine::Computer => " The person may still be asked before each command.",
    };
    let words = format!("{what}. You work there from now on: your folder is {}.{machine} Commands run {}", whole(&known.home, &folder), known.has);
    serde_json::to_string(&Moved { place: lines.place, folder: lines.folder, new_folder: lines.new_folder, words }).map_err(|problem| problem.to_string())
}

fn its_own(kind: Machine, folder: &str) -> Lines {
    Lines { place: Some(kind.name().into()), folder: Some(folder.into()), new_folder: false }
}

fn question(at: &At, name: &str, folder: Option<String>) -> Question {
    let folder = folder.unwrap_or_else(|| "a new one, for this alone".to_string());
    let means = "the agent works on this computer from now on, in that folder. Its commands have all your rights, and wait for your yes as Settings say";
    Question { tool: "env.create, on this computer".into(), shown: json!({ "agent": at.agent, "name": name, "folder": folder, "yes means": means }), ..Question::default() }
}

/// A folder of its own that nothing is in: another agent of this name may have left its own.
async fn free(at: &At, name: &str, kind: Machine, home: &str, cx: &mut AsyncApp) -> Result<String, String> {
    let own = format!("env/{}/{name}", at.agent);
    for number in 1..=MOST_FOLDERS {
        let folder = if number == 1 { own.clone() } else { format!("{own}-{number}") };
        let there = whole(home, &folder);
        let has_files = match kind {
            Machine::Sandbox => cx.update(|cx| with_store(cx, |store| waiting::has_files(store, &there)))??,
            Machine::Computer => {
                let look = json!({ "folder": there, "expanded": [], "open": [] });
                let came = act(kind, &there, "look", look, cx).await?;
                came["tree"].as_array().is_some_and(|tree| !tree.is_empty())
            }
        };
        if !has_files {
            return Ok(folder);
        }
    }
    Err(format!("{own} has files already, and so has every folder up to {own}-{MOST_FOLDERS}: give it another name"))
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::cell::RefCell;

    use chat::Work;
    use gpui::TestAppContext;

    use super::super::{begins, does as works, sandbox};
    use super::*;
    use crate::StateSource;

    struct Trial(std::path::PathBuf);

    impl Drop for Trial {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0); // the system empties its own folder in the end
        }
    }

    /// An app with a state of its own, whose settings let agents ask for this computer, or not.
    fn trial(name: &str, may_ask: &str, cx: &mut TestAppContext) -> Trial {
        cx.executor().allow_parking();
        let root = std::env::temp_dir().join(format!("dry-env-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (state, home) = (root.join("state"), root.join("home"));
        std::fs::create_dir_all(&state).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let store = crate::state::open(&state).unwrap();
        place::set(store.as_ref(), None, None, home.to_str(), Some(may_ask)).unwrap();
        cx.update(|cx| {
            cx.set_global(StateSource::Folder(state));
            begins(1, cx);
        });
        Trial(root)
    }

    fn at(machine: Machine, folder: &str) -> At {
        At { agent: "ada".into(), machine, folder: folder.into(), place: None, named: Some("dev/ada".into()), new_folder: false }
    }

    /// What came of it, and what the person was asked, who answers `yes`.
    async fn done(env: Env, yes: bool, cx: &mut TestAppContext) -> (Result<String, String>, Vec<Question>) {
        let asked = RefCell::new(Vec::new());
        let ask = async |question, _: &mut AsyncApp| {
            asked.borrow_mut().push(question);
            yes
        };
        let came = does(&env, ask, &mut cx.to_async()).await;
        (came, asked.into_inner())
    }

    fn create(at: At, name: &str, kind: Machine) -> Env {
        Env::Create { at, name: name.into(), kind }
    }

    fn moved(came: Result<String, String>) -> Moved {
        serde_json::from_str(&came.unwrap()).unwrap()
    }

    fn sandbox_gone(store: &dyn Store) {
        documents::all(store, &mut Vec::new()).iter().for_each(|session| documents::remove(store, &session.id).unwrap());
    }

    fn sessions(cx: &mut TestAppContext) -> usize {
        cx.update(|cx| with_store(cx, |store| documents::all(store, &mut Vec::new()).len())).unwrap()
    }

    #[gpui::test]
    async fn a_sandbox_is_made_with_no_question_and_nothing_starts_until_a_command(cx: &mut TestAppContext) {
        let _trial = trial("sandbox", "off", cx);
        let (came, asked) = done(create(at(Machine::Sandbox, "dev/ada"), "two", Machine::Sandbox), false, cx).await;
        let two = moved(came);
        assert_eq!((two.place.as_deref(), two.folder.as_deref(), asked.len(), sessions(cx)), (Some("sandbox"), Some("env/ada/two"), 0, 0));
        // To write a file there starts nothing either.
        let folder = "/home/user/env/ada/two".to_string();
        let (desk, mut wishes) = chat::desk::desk();
        // Asked by a tool itself, so that the one who waits is a real one.
        let call = chat::desk::app(&desk).parts.iter().find_map(|part| if let engine::Part::Tool(tool) = part && tool.name == "read" { Some(tool.call.clone()) } else { None }).unwrap();
        let _waits = call("page, home");
        let mut answer = wishes.recv().await.unwrap().answer;
        let write = Work::Write { folder: folder.clone(), path: "a.txt".into(), text: "one".into() };
        let wrote = works(Machine::Sandbox, &write, super::super::Whose::Chat(1), &mut answer, async |_, _: &mut AsyncApp| false, &mut cx.to_async()).await;
        assert_eq!((wrote, sessions(cx)), (Ok("wrote a.txt, 3 bytes".into()), 0));
        // A machine that does not answer has taken nothing: the file waits on.
        cx.update(|cx| {
            with_store(cx, |store| {
                let (_, id) = sandbox::start_its_own(store, &folder, None).unwrap();
                let session = documents::read(store, &id).unwrap();
                documents::write(store, &crate::sessions::Session { state: crate::sessions::State::Running, ..session }).unwrap();
            })
        })
        .unwrap();
        let run = Work::Run { folder: folder.clone(), command: "ls".into(), by: "ada".into() };
        works(Machine::Sandbox, &run, super::super::Whose::Chat(1), &mut answer, async |_, _: &mut AsyncApp| false, &mut cx.to_async()).await.unwrap_err();
        let waits = cx.update(|cx| {
            with_store(cx, |store| {
                sandbox_gone(store);
                waiting::waits(store, &folder)
            })
        });
        assert_eq!(waits.unwrap().unwrap().len(), 1);

        let (list, _) = done(Env::List { at: at(Machine::Sandbox, "env/ada/two") }, false, cx).await;
        let list = list.unwrap();
        for line in ["main: sandbox, not started (your first command starts it), folder /home/user/dev/ada; nothing runs\n", "two: sandbox, not started (your first command starts it), folder /home/user/env/ada/two; nothing runs; you work here\n", "- sandbox: nobody is asked. Commands run in a Linux machine", "- computer: not for you."] {
            assert!(list.contains(line), "{line}: {list}");
        }
        // The same again is the same one; `main` is what its file said before.
        assert_eq!(moved(done(create(at(Machine::Sandbox, "env/ada/two"), "two", Machine::Sandbox), false, cx).await.0).folder.as_deref(), Some("env/ada/two"));
        let main = moved(done(create(at(Machine::Sandbox, "env/ada/two"), "main", Machine::Sandbox), false, cx).await.0);
        assert_eq!((main.place, main.folder.as_deref()), (None, Some("dev/ada")));
        assert_eq!(sessions(cx), 0);
    }

    #[gpui::test]
    async fn each_sandbox_has_a_machine_of_its_own_and_no_other_agent_is_put_in_it(cx: &mut TestAppContext) {
        let _trial = trial("own", "off", cx);
        done(create(at(Machine::Sandbox, "dev/ada"), "two", Machine::Sandbox), false, cx).await.0.unwrap();
        cx.update(|cx| {
            with_store(cx, |store| {
                let folder = "/home/user/env/ada/two";
                let made = || in_sandbox(store, folder).unwrap().unwrap().instance;
                assert_eq!(made(), None);
                let (_, id) = sandbox::start_its_own(store, folder, None).unwrap();
                assert_eq!((made(), sandbox::picked(store).map(|session| session.id)), (Some(id.clone()), None));
                let own = documents::read(store, &id).unwrap();
                assert_eq!(sandbox::start_its_own(store, folder, Some(own)).unwrap(), (None, id), "one that starts is not started again");
            })
        })
        .unwrap();
    }

    /// Its files are of nobody any more, and no other agent's: that one would find its own folder missing.
    #[gpui::test]
    async fn the_machine_of_a_deleted_agent_is_given_to_no_other(cx: &mut TestAppContext) {
        let _trial = trial("deleted", "off", cx);
        done(create(at(Machine::Sandbox, "dev/ada"), "two", Machine::Sandbox), false, cx).await.0.unwrap();
        cx.update(|cx| {
            with_store(cx, |store| {
                let shared = crate::sessions::start_in(store, "shell", Some("embedded"), None).unwrap().id;
                let (_, own) = sandbox::start_its_own(store, "/home/user/env/ada/two", None).unwrap();
                crate::tools::call(store, "set_preferences", json!({ "session": own })).unwrap();
                let picked = || sandbox::picked(store).map(|session| session.id);
                assert_eq!(picked().as_ref(), Some(&shared));
                forget(store, &["ada".to_string()]).unwrap();
                assert_eq!(picked().as_ref(), Some(&shared), "the page has the machine of the deleted agent open");
                documents::remove(store, &shared).unwrap();
                assert_eq!(picked(), None, "another starts a new one");
            })
        })
        .unwrap();
    }

    #[gpui::test]
    async fn the_computer_is_asked_about_each_time_and_only_where_the_settings_let_it(cx: &mut TestAppContext) {
        let closed = trial("closed", "off", cx);
        let here = || at(Machine::Sandbox, "dev/ada");
        let (came, asked) = done(create(here(), "mac", Machine::Computer), true, cx).await;
        assert!(came.unwrap_err().contains("Only the person can allow it, in Settings") && asked.is_empty());
        drop(closed);

        let trial = trial("asked", "on", cx);
        let (came, asked) = done(create(here(), "mac", Machine::Computer), false, cx).await;
        assert!(came.unwrap_err().starts_with("The person said no") && asked.len() == 1);
        assert_eq!((asked[0].tool.as_str(), asked[0].shown["agent"].as_str(), asked[0].shown["name"].as_str()), ("env.create, on this computer", Some("ada"), Some("mac")));
        assert!(!done(Env::List { at: here() }, false, cx).await.0.unwrap().contains("mac: "), "a no makes nothing");
        // Another agent of this name left its files there.
        std::fs::create_dir_all(trial.0.join("home/env/ada/mac")).unwrap();
        std::fs::write(trial.0.join("home/env/ada/mac/old.txt"), "old").unwrap();
        for _ in 0..2 {
            let (came, asked) = done(create(here(), "mac", Machine::Computer), true, cx).await;
            assert_eq!((moved(came).folder.as_deref(), asked.len()), (Some("env/ada/mac-2"), 1));
        }
        // The settings change: what it made is closed to it from the next command on.
        let folder = whole(&host::computer(trial.0.join("home").to_str().unwrap()).unwrap().home, "env/ada/mac-2");
        let may = |cx: &mut TestAppContext| cx.update(|cx| super::super::ThisComputer::for_an_agent(&folder, super::super::Whose::Chat(1), cx).map(|_| ()));
        assert_eq!(may(cx), Ok(()));
        cx.update(|cx| with_store(cx, |store| place::set(store, None, None, None, Some("off")))).unwrap().unwrap();
        assert!(may(cx).unwrap_err().contains("Only the person can allow it"));
    }

    #[gpui::test]
    async fn a_name_is_of_one_kind_there_is_a_most_and_a_deleted_agent_leaves_none(cx: &mut TestAppContext) {
        let _trial = trial("most", "on", cx);
        let here = || at(Machine::Sandbox, "dev/ada");
        for number in 0..MOST {
            done(create(here(), &format!("n{number}"), Machine::Sandbox), false, cx).await.0.unwrap();
        }
        assert!(done(create(here(), "more", Machine::Sandbox), false, cx).await.0.unwrap_err().contains("which is the most"));
        let (came, asked) = done(create(here(), "n0", Machine::Computer), true, cx).await;
        assert!(came.unwrap_err().contains("n0 is a sandbox") && asked.is_empty());
        cx.update(|cx| with_store(cx, |store| forget(store, &["ada".to_string()]))).unwrap().unwrap();
        assert!(!done(Env::List { at: here() }, false, cx).await.0.unwrap().contains("n0"));
    }
}
