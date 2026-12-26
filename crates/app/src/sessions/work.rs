//! work.rs: what an agent does in its own folder: look at it, write or change a file, run a command,
//! start one that goes on, and see the page that one serves. Where, is a `Place`.
//!
//! ```text
//!   terminal.run(sh hello.sh) ─► does ─► Place::at_rest: can it be answered with nothing started? ─yes─► that
//!                                          │ no
//!                                          ▼
//!                                        Place::ready ─► a yes, where the place wants one ─► Place::act ─► "hello [exit 0]"
//!                                          │
//!      Sandbox (sandbox.rs)  ◄─────────────┴─────────────►  ThisComputer (computer.rs)
//!      a Linux machine: host::in_instance ─► tools.js act()     host::on_this_computer ─► Computer::act()
//! ```
//!
//! Both take and answer the same JSON, so nothing but what comes before `act` differs. An agent works in
//! the one its file or the person names (`chat::Machines`). Files written while the sandbox does not run
//! wait for it (`waiting.rs`); the places an agent makes for itself are in `environments.rs`.

mod computer;
pub mod environments;
mod sandbox;
mod waiting;

use std::collections::BTreeMap;

use chat::{Answer, Machine, Target, Work};
use gpui::{App, AsyncApp, Global};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::desk::Question;
use computer::ThisComputer;
pub use computer::terminal_in_folder;
#[cfg(all(unix, not(target_os = "ios")))]
pub use computer::told_whole;
use sandbox::Sandbox;
pub(super) use sandbox::picked;

/// How long a command may run, in seconds: a whole build, with its tests.
const MOST_SECONDS: u32 = 600;

/// Where agents work. There are two, and each is asked in the same words.
trait Place {
    /// What came of this work, when nothing has to be started for it; none when it does, or all is ready.
    fn at_rest(&self, _: &Work, _: &mut App) -> Option<Result<String, String>> {
        None
    }

    /// Get it ready, and give what its answers begin with: its name.
    async fn ready(&mut self, cx: &mut AsyncApp) -> Result<String, String>;

    /// What the person is to agree to before this work is done; none when it needs no yes.
    fn question(&self, work: &Work, cx: &mut App) -> Result<Option<Question>, String>;

    /// `act` in `unkernel/tools.js`: what is done and what it needs, and all that came of it.
    async fn act(&self, what: &str, given: &Value) -> Result<String, String>;

    /// This work was done there, and answered so.
    fn did(&self, _: &Work, _: &str, _: &mut App) {}

    /// Nobody waits for this work any more: end what of it goes on.
    async fn let_go(&self, work: &Work) -> Result<(), String>;
}

/// What a place says of one piece of work.
#[derive(Deserialize)]
struct Came {
    words: String,
    failed: bool,
}

/// What stays the same from the first piece of work of a request until that one has ended. The person may
/// open another instance meanwhile, and the agent stays where its files are.
#[derive(Default)]
struct Held {
    /// The folder worked in last, and the instance it is in, once one is.
    place: Option<(String, String)>,
    /// The person said yes to a command on this computer, for all of this request.
    may_run: bool,
}

/// By the number of the request (`ink::begins`): each pane may have one, and none has another's place or yes.
#[derive(Default)]
struct InUse(BTreeMap<usize, Held>);
impl Global for InUse {}

/// Whose work it is. What the person said yes to for one request of a chat, by its number, is no yes to
/// another, nor to a quest: a quest keeps its own (`chat::quest::asks`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Chat(usize),
    Quest,
}

/// This request of an agent begins.
pub fn begins(request: usize, cx: &mut App) {
    cx.default_global::<InUse>().0.insert(request, Held::default());
}

/// It has ended, and no other with it.
pub fn ends(request: usize, cx: &mut App) {
    cx.default_global::<InUse>().0.remove(&request);
}

fn held(whose: Whose, cx: &App) -> Option<&Held> {
    let Whose::Chat(request) = whose else { return None };
    cx.try_global::<InUse>()?.0.get(&request)
}

/// Keep something of this request while it runs; of one that has ended, or of a quest, nothing is kept.
fn keep(whose: Whose, cx: &mut App, change: impl FnOnce(&mut Held)) {
    let Whose::Chat(request) = whose else { return };
    if let Some(held) = cx.default_global::<InUse>().0.get_mut(&request) {
        change(held);
    }
}

/// The instance this request works in, once it does.
fn instance_of(whose: Whose, cx: &App) -> Option<String> {
    held(whose, cx)?.place.as_ref().map(|(_, id)| id.clone())
}

/// The instance that the last request at work in this folder is in.
fn instance_with(folder: &str, cx: &App) -> Option<String> {
    let mut places = cx.try_global::<InUse>()?.0.values().rev().filter_map(|held| held.place.as_ref());
    places.find(|(used, _)| used == folder).map(|(_, id)| id.clone())
}

/// The instances that agents work in now.
#[cfg(target_family = "wasm")]
pub fn instances_in_use(cx: &App) -> Vec<String> {
    cx.try_global::<InUse>().into_iter().flat_map(|in_use| in_use.0.values()).filter_map(|held| Some(held.place.as_ref()?.1.clone())).collect()
}

/// How the place an agent works in stands, for the page beside them.
#[derive(Clone, Debug, PartialEq)]
pub enum Stands {
    /// No instance was made yet.
    None,
    Starting,
    /// The instance runs: its id.
    Runs(String),
    /// Another tab of this browser runs it: its id.
    InAnotherTab(String),
    /// It does not run, and why when it could not start.
    Stopped(Option<String>),
    /// It is this computer, which is always there.
    Here,
    /// There is no such place in this app, and why.
    Nowhere(String),
}

impl Stands {
    /// Work can be done there now.
    pub fn is_there(&self) -> bool {
        matches!(self, Stands::Runs(_) | Stands::Here)
    }
}

/// The one that the agent of this folder works in.
pub fn stands(machine: Machine, folder: &str, cx: &mut App) -> Stands {
    match machine {
        Machine::Sandbox => sandbox::stands(folder, cx),
        Machine::Computer => computer::stands(cx),
    }
}

/// What the person does in an agent's folder, from the page beside the messages: nobody is asked, for it
/// is they who do it. It starts no instance: while none runs they have the files that wait for it.
pub async fn act(machine: Machine, folder: &str, what: &str, mut given: Value, cx: &mut AsyncApp) -> Result<Value, String> {
    given["folder"] = json!(folder);
    let answer = match machine {
        Machine::Sandbox => sandbox::persons(folder, what, &given, cx).await?,
        Machine::Computer => cx.update(|cx| ThisComputer::of(cx))?.act(what, &given).await?,
    };
    let came: Value = serde_json::from_str(&answer).map_err(|problem| format!("its answer could not be read: {problem}"))?;
    match came["failed"].as_bool() {
        Some(true) => Err(came["words"].as_str().unwrap_or_default().to_string()),
        _ => Ok(came),
    }
}

const LET_GO: &str = "let go of: the person stopped the request";
const REFUSED: &str = "The person said no to this command, so it was not run. Do not try it in other words: go on without it, or ask them what they want instead.";

/// Do what an agent asks in the place it works in, and give what came of it. `ask` shows the person a
/// question and waits for their answer.
pub async fn does(machine: Machine, work: &Work, whose: Whose, answer: &mut Answer, ask: impl AsyncFnOnce(Question, &mut AsyncApp) -> bool, cx: &mut AsyncApp) -> Result<String, String> {
    match machine {
        Machine::Sandbox => does_in(&mut Sandbox::of(work.folder(), whose), work, whose, answer, ask, cx).await,
        Machine::Computer => {
            let mut place = cx.update(|cx| ThisComputer::for_an_agent(work.folder(), whose, cx))?;
            does_in(&mut place, work, whose, answer, ask, cx).await
        }
    }
}

/// The same in one place, with the place's name before what came; of what the chat reads by itself, all
/// that was answered. Once the person stopped the request nothing more is begun, and a command is ended.
async fn does_in(place: &mut impl Place, work: &Work, whose: Whose, answer: &mut Answer, ask: impl AsyncFnOnce(Question, &mut AsyncApp) -> bool, cx: &mut AsyncApp) -> Result<String, String> {
    let let_go = || LET_GO.to_string();
    if answer.is_let_go() {
        return Err(let_go());
    }
    if let Some(came) = cx.update(|cx| place.at_rest(work, cx)) {
        return came;
    }
    let name = answer.or_let_go(place.ready(cx)).await.ok_or_else(let_go)??;
    if let Some(question) = cx.update(|cx| place.question(work, cx))? {
        // (Only a yes goes on. That nobody waits any more is no yes.)
        if !answer.or_let_go(ask(question, cx)).await.ok_or_else(let_go)? {
            return Err(REFUSED.to_string());
        }
        cx.update(|cx| keep(whose, cx, |held| held.may_run = true));
    }
    let Some((what, given)) = asked(work)? else { return Ok(format!("{name}: it is ready")) };
    let Some(answered) = answer.or_let_go(place.act(what, &given)).await else {
        place.let_go(work).await?;
        return Err(let_go());
    };
    let answered = answered?;
    cx.update(|cx| place.did(work, &answered, cx));
    let came: Came = serde_json::from_str(&answered).map_err(|problem| format!("{name}: its answer could not be read: {problem}"))?;
    match (work, came.failed) {
        (_, true) => Err(format!("{name}: {}", came.words)),
        (Work::Look { .. } | Work::Runs { .. } | Work::Preview { .. } | Work::Press { .. } | Work::Fill { .. }, false) => Ok(answered),
        _ => Ok(format!("{name}: {}", came.words)),
    }
}

/// The work as `act` in `unkernel/tools.js` takes it; none when there is nothing to do once it is ready.
pub(crate) fn asked(work: &Work) -> Result<Option<(&'static str, Value)>, String> {
    Ok(Some(match work {
        Work::Wake { .. } => return Ok(None),
        // (A command of the code's own, which each machine has a shell for.)
        Work::Copy { folder, .. } | Work::TakeIn { folder, .. } | Work::Compare { folder, .. } | Work::Room { folder } | Work::Remove { folder, .. } => ("run", json!({ "folder": folder, "command": chat::desk::with_copies(work).ok_or("no work with copies")??, "by": work.whose(), "seconds": MOST_SECONDS })),
        Work::Look { folder, expanded, open, .. } => ("look", json!({ "folder": folder, "expanded": expanded, "open": open })),
        Work::Write { folder, path, text } => ("write", json!({ "folder": folder, "path": path, "text": text })),
        Work::Edit { folder, path, old, new } => ("edit", json!({ "folder": folder, "path": path, "old": old, "new": new })),
        Work::Run { folder, command, by } => ("run", json!({ "folder": folder, "command": command, "by": by, "seconds": MOST_SECONDS })),
        Work::Piece { folder, path, at, most } => ("piece", json!({ "folder": folder, "path": path, "at": at, "most": most })),
        Work::Start { folder, name, command, .. } => ("start", json!({ "folder": folder, "name": name, "command": command })),
        Work::Runs { folder } => ("runs", json!({ "folder": folder })),
        Work::Output { folder, name } => ("output", json!({ "folder": folder, "name": name })),
        Work::Suspend { folder, name } => ("suspend", json!({ "folder": folder, "name": name })),
        Work::Resume { folder, name } => ("resume", json!({ "folder": folder, "name": name })),
        Work::Stop { folder, name } => ("stop", json!({ "folder": folder, "name": name })),
        Work::Preview { folder, port, path, width } => ("preview", json!({ "folder": folder, "port": port, "path": path, "width": width, "picture": true })),
        Work::Press { folder, on: Target::Selector(selector) } => ("press", json!({ "folder": folder, "selector": selector, "picture": true })),
        Work::Press { folder, on: Target::Words(words) } => ("press", json!({ "folder": folder, "text": words, "picture": true })),
        Work::Fill { folder, on: Target::Selector(selector), text } => ("fill", json!({ "folder": folder, "selector": selector, "text": text, "picture": true })),
        Work::Fill { folder, on: Target::Words(label), text } => ("fill", json!({ "folder": folder, "label": label, "text": text, "picture": true })),
    }))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    /// The names `act` in `unkernel/tools.js` reads: one misspelt here would be missing there.
    #[test]
    fn each_piece_of_work_is_asked_for_by_the_names_the_machines_page_reads() {
        let asked = |work: &Work| super::asked(work).unwrap().unwrap();
        let folder = || "/home/user/dev/ada".to_string();
        let look = Work::Look { folder: folder(), expanded: vec!["src".into()], open: vec!["a.py".into()], needs: None };
        assert_eq!(asked(&look), ("look", json!({ "folder": folder(), "expanded": ["src"], "open": ["a.py"] })));
        let edit = Work::Edit { folder: folder(), path: "a.py".into(), old: "1".into(), new: "2".into() };
        assert_eq!(asked(&edit), ("edit", json!({ "folder": folder(), "path": "a.py", "old": "1", "new": "2" })));
        let run = Work::Run { folder: folder(), command: "ls".into(), by: "ada".into() };
        assert_eq!(asked(&run), ("run", json!({ "folder": folder(), "command": "ls", "by": "ada", "seconds": 600 })));
        // (What the code does with copies is a command of its own, in the same folder.)
        let (what, given) = asked(&Work::Copy { folder: folder(), from: None, to: "a-1.2/0".into() });
        assert_eq!((what, &given["folder"], &given["by"]), ("run", &json!(folder()), &json!("/home/user/dev/ada.copies/a-1.2/0")));
        assert!(given["command"].as_str().unwrap().ends_with("sh '/home/user/dev/ada.copies/a-1.2/0' '/home/user/dev/ada'"), "{given}");
        assert!(super::asked(&Work::Remove { folder: folder(), copy: "../bo".into() }).is_err());
        let start = Work::Start { folder: folder(), name: "web".into(), command: "python3 a.py".into(), by: "ada".into() };
        assert_eq!(asked(&start), ("start", json!({ "folder": folder(), "name": "web", "command": "python3 a.py" })));
        assert_eq!(asked(&Work::Suspend { folder: folder(), name: "web".into() }), ("suspend", json!({ "folder": folder(), "name": "web" })));
        let preview = Work::Preview { folder: folder(), port: None, path: Some("/".into()), width: Some(390) };
        assert_eq!(asked(&preview), ("preview", json!({ "folder": folder(), "port": null, "path": "/", "width": 390, "picture": true })));
        assert_eq!(asked(&Work::Press { folder: folder(), on: Target::Words("Add".into()) }), ("press", json!({ "folder": folder(), "text": "Add", "picture": true })));
        let fill = Work::Fill { folder: folder(), on: Target::Words("Name".into()), text: "Ada".into() };
        assert_eq!(asked(&fill), ("fill", json!({ "folder": folder(), "label": "Name", "text": "Ada", "picture": true })));
    }
}
