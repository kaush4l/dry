//! work.rs: what an agent does in an instance, in its own folder: look at it, write or change a
//! file, run a command, start one that goes on, and see the page that one serves.
//!
//! ```text
//!   terminal.run(sh hello.sh) ─► in_use: the instance the server page has open, else the newest,
//!                                 else a new one ─► running: its machine has booted
//!                                 ─► host::in_instance ─► tools.js act() ─► "hello [exit 0]"
//! ```
//!
//! It is the same machine the person types into on the server page, and an agent's folder is in the
//! same home folder, so each sees the other's files. Nobody is asked first: a command there reaches
//! its own machine and nothing of the person's (`Mode::Embedded`). A session that runs on the
//! computer itself is never used here.

use std::time::Duration;

use chat::{Answer, Target, Work};
use dry_core::Preferences;
use dry_core::machine::Mode;
use gpui::{App, AsyncApp, Global};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Session, State, documents};
use crate::store::Store;
use crate::{state, tools};

/// How often a starting instance is looked at, and how often at most: a minute and a half.
const LOOK: Duration = Duration::from_millis(100);
const MOST_LOOKS: usize = 900;
/// How long a command may run, in seconds: a whole build, with its tests.
const MOST_SECONDS: u32 = 600;

/// What the machine's page says of one piece of work.
#[derive(Deserialize)]
struct Came {
    words: String,
    failed: bool,
}

/// The instance an agent works in, from its first piece of work until its request has ended: the
/// person may open another one meanwhile, and the agent stays where its files are.
#[derive(Default)]
struct InUse {
    is_working: bool,
    id: Option<String>,
}
impl Global for InUse {}

/// An agent begins a request.
pub fn begins(cx: &mut App) {
    cx.set_global(InUse { is_working: true, id: None });
}

/// Its request has ended.
pub fn ends(cx: &mut App) {
    cx.set_global(InUse::default());
}

/// The instance an agent works in now, if one does.
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub fn of_the_agent(cx: &App) -> Option<String> {
    cx.try_global::<InUse>().and_then(|in_use| in_use.id.clone())
}

/// How the instance the agents work in stands, for the page beside them.
#[derive(Clone, Debug, PartialEq)]
pub enum Stands {
    /// None was made yet.
    None,
    Starting,
    /// It runs: its id.
    Runs(String),
    /// Another tab of this browser runs it: its id.
    InAnotherTab(String),
    /// It does not run, and why when it could not start.
    Stopped(Option<String>),
}

pub fn stands(cx: &mut App) -> Stands {
    let used = of_the_agent(cx);
    let session = crate::with_store(cx, |store| used.and_then(|id| documents::read(store, &id).ok()).or_else(|| picked(store)));
    let Ok(Some(session)) = session else { return Stands::None };
    match &session.state {
        State::Running => Stands::Runs(session.id),
        State::Asked => Stands::Starting,
        State::Failed(_) if super::is_in_another_tab(&session) => Stands::InAnotherTab(session.id),
        State::Failed(why) => Stands::Stopped(Some(why.clone())),
        State::Ended(_) | State::Closed => Stands::Stopped(None),
    }
}

/// What the person does in the instance that runs, from the page beside the messages: `act` in
/// `unkernel/tools.js`, and all it answered. It starts none.
pub async fn act(what: &str, given: Value, cx: &mut AsyncApp) -> Result<Value, String> {
    let Stands::Runs(id) = cx.update(stands) else { return Err("the instance does not run".to_string()) };
    let answer = crate::host::in_instance(&id, what, &given.to_string()).await?;
    let came: Value = serde_json::from_str(&answer).map_err(|problem| format!("its answer could not be read: {problem}"))?;
    match came["failed"].as_bool() {
        Some(true) => Err(came["words"].as_str().unwrap_or_default().to_string()),
        _ => Ok(came),
    }
}

const LET_GO: &str = "let go of: the person stopped the request";

/// Do it, and give what came of it with the instance's name; of what the chat reads by itself, all
/// the machine's page answered. Once the person stopped the request, a command is ended there.
pub async fn does(work: &Work, answer: &mut Answer, cx: &mut AsyncApp) -> Result<String, String> {
    let id = cx.update(in_use)?;
    cx.update(|cx| {
        if let Some(in_use) = cx.try_global::<InUse>().filter(|in_use| in_use.is_working).map(|_| InUse { is_working: true, id: Some(id.clone()) }) {
            cx.set_global(in_use);
        }
    });
    // Let go of while the machine starts, it never reaches the machine.
    let Some(name) = answer.or_let_go(running(&id, cx)).await else { return Err(LET_GO.to_string()) };
    let name = name?;
    let (what, given) = asked(work);
    let doing = given.to_string();
    let Some(answered) = answer.or_let_go(crate::host::in_instance(&id, what, &doing)).await else {
        if let Work::Run { by, .. } = work {
            crate::host::in_instance(&id, "halt", &json!({ "by": by }).to_string()).await?;
        }
        return Err(LET_GO.to_string());
    };
    let answered = answered?;
    let came: Came = serde_json::from_str(&answered).map_err(|problem| format!("{name}: its answer could not be read: {problem}"))?;
    match (work, came.failed) {
        (_, true) => Err(format!("{name}: {}", came.words)),
        (Work::Look { .. } | Work::Runs | Work::Preview { .. } | Work::Press { .. } | Work::Fill { .. }, false) => Ok(answered),
        _ => Ok(format!("{name}: {}", came.words)),
    }
}

/// The work as `act` in `unkernel/tools.js` takes it.
fn asked(work: &Work) -> (&'static str, Value) {
    match work {
        Work::Look { folder, expanded, open } => ("look", json!({ "folder": folder, "expanded": expanded, "open": open })),
        Work::Write { folder, path, text } => ("write", json!({ "folder": folder, "path": path, "text": text })),
        Work::Edit { folder, path, old, new } => ("edit", json!({ "folder": folder, "path": path, "old": old, "new": new })),
        Work::Run { folder, command, by } => ("run", json!({ "folder": folder, "command": command, "by": by, "seconds": MOST_SECONDS })),
        Work::Start { folder, name, command } => ("start", json!({ "folder": folder, "name": name, "command": command })),
        Work::Runs => ("runs", json!({})),
        Work::Output { name } => ("output", json!({ "name": name })),
        Work::Suspend { name } => ("suspend", json!({ "name": name })),
        Work::Resume { name } => ("resume", json!({ "name": name })),
        Work::Stop { name } => ("stop", json!({ "name": name })),
        Work::Preview { port, path, width } => ("preview", json!({ "port": port, "path": path, "width": width, "picture": true })),
        Work::Press { on: Target::Selector(selector) } => ("press", json!({ "selector": selector, "picture": true })),
        Work::Press { on: Target::Words(words) } => ("press", json!({ "text": words, "picture": true })),
        Work::Fill { on: Target::Selector(selector), text } => ("fill", json!({ "selector": selector, "text": text, "picture": true })),
        Work::Fill { on: Target::Words(label), text } => ("fill", json!({ "label": label, "text": text, "picture": true })),
    }
}

/// The id of the instance to work in, asked to start when it does not run.
/// One that another tab runs is not taken from it: only the person does that.
fn in_use(cx: &mut App) -> Result<String, String> {
    let used = of_the_agent(cx);
    let (call, id) = crate::with_store(cx, |store| -> Result<_, String> {
        let used = used.and_then(|id| documents::read(store, &id).ok()).filter(|session| session.state.alive());
        let call = match used.or_else(|| picked(store)) {
            Some(session) if session.state.alive() => return Ok((None, session.id)),
            Some(session) if super::is_in_another_tab(&session) => return Err(super::embedded::IN_ANOTHER_TAB.to_string()),
            Some(session) => ("set_preferences".to_string(), json!({ "session": session.id })),
            None => ("start_session".to_string(), json!({ "kind": "shell", "mode": "embedded" })),
        };
        tools::call(store, &call.0, call.1.clone())?;
        // Either of the two makes it the open one.
        let session = picked(store).ok_or("no instance was started")?;
        Ok((Some(call), session.id))
    })??;
    if let Some(call) = call {
        crate::show_change(&call, cx)?;
    }
    Ok(id)
}

/// The instance the server page has open, else the newest.
pub(super) fn picked(store: &dyn Store) -> Option<Session> {
    let open = state::read_or_new::<Preferences>(store, state::PREFERENCES).view.session;
    let mut instances: Vec<Session> = documents::all(store, &mut Vec::new()).into_iter().filter(|session| session.mode == Mode::Embedded).collect();
    let at = instances.iter().position(|session| Some(&session.id) == open.as_ref());
    match at {
        Some(at) => Some(instances.swap_remove(at)),
        None => instances.into_iter().max_by_key(|session| session.number),
    }
}

/// Wait until the machine of `id` has booted, and give the instance's name.
async fn running(id: &str, cx: &mut AsyncApp) -> Result<String, String> {
    for _ in 0..MOST_LOOKS {
        let session = cx.update(|cx| crate::with_store(cx, |store| documents::read(store, id)))??;
        match &session.state {
            State::Running => return Ok(session.name()),
            State::Asked => cx.background_executor().timer(LOOK).await,
            State::Failed(why) if super::is_in_another_tab(&session) => return Err(why.clone()),
            State::Failed(why) => return Err(format!("{} did not start: {why}", session.name())),
            State::Ended(_) | State::Closed => return Err(format!("{} was stopped while it started", session.name())),
        }
    }
    Err(format!("{id} did not start in {} seconds", MOST_LOOKS as u128 * LOOK.as_millis() / 1000))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;

    fn session(store: &dyn Store, number: u32, mode: Mode) -> Session {
        let session = Session { id: format!("shell-{number}"), number, kind: "shell".into(), mode, folder: "/home/user".into(), ran: true, state: State::Running };
        documents::write(store, &session).unwrap();
        session
    }

    /// The names `act` in `unkernel/tools.js` reads: one misspelt here would be missing there.
    #[test]
    fn each_piece_of_work_is_asked_for_by_the_names_the_machines_page_reads() {
        let folder = || "/home/user/dev/ada".to_string();
        let look = Work::Look { folder: folder(), expanded: vec!["src".into()], open: vec!["a.py".into()] };
        assert_eq!(asked(&look), ("look", json!({ "folder": folder(), "expanded": ["src"], "open": ["a.py"] })));
        let edit = Work::Edit { folder: folder(), path: "a.py".into(), old: "1".into(), new: "2".into() };
        assert_eq!(asked(&edit), ("edit", json!({ "folder": folder(), "path": "a.py", "old": "1", "new": "2" })));
        let run = Work::Run { folder: folder(), command: "ls".into(), by: "ada".into() };
        assert_eq!(asked(&run), ("run", json!({ "folder": folder(), "command": "ls", "by": "ada", "seconds": 600 })));
        let start = Work::Start { folder: folder(), name: "web".into(), command: "python3 a.py".into() };
        assert_eq!(asked(&start), ("start", json!({ "folder": folder(), "name": "web", "command": "python3 a.py" })));
        assert_eq!(asked(&Work::Suspend { name: "web".into() }), ("suspend", json!({ "name": "web" })));
        let preview = Work::Preview { port: None, path: Some("/".into()), width: Some(390) };
        assert_eq!(asked(&preview), ("preview", json!({ "port": null, "path": "/", "width": 390, "picture": true })));
        assert_eq!(asked(&Work::Press { on: Target::Words("Add".into()) }), ("press", json!({ "text": "Add", "picture": true })));
        let fill = Work::Fill { on: Target::Words("Name".into()), text: "Ada".into() };
        assert_eq!(asked(&fill), ("fill", json!({ "label": "Name", "text": "Ada", "picture": true })));
    }

    /// The open one is used, else the newest; one that runs on the computer itself never is.
    #[test]
    fn the_agent_works_in_the_open_instance_and_never_on_the_computer_itself() {
        let store = Database::in_memory();
        let used = || picked(&store).map(|session| session.name());
        session(&store, 1, Mode::Native);
        tools::call(&store, "set_preferences", json!({ "session": "shell-1" })).unwrap();
        assert_eq!(used(), None);
        session(&store, 2, Mode::Embedded);
        session(&store, 3, Mode::Embedded);
        assert_eq!(used().as_deref(), Some("instance 3"));
        tools::call(&store, "set_preferences", json!({ "session": "shell-2" })).unwrap();
        assert_eq!(used().as_deref(), Some("instance 2"));
    }
}
