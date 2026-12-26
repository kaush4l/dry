//! sandbox.rs: agents work in a Linux machine inside the app (`unkernel/`), an instance.
//!
//! ```text
//!   at_rest: it does not run, and need not ─► what is known of the folder (`waiting.rs`)
//!   ready:   in_use: the folder's own instance, else the one the server page has open, else the newest,
//!                    else a new one
//!       ─► running: its machine has booted ─► the files that wait are written ─► host::in_instance ─► tools.js act()
//! ```
//!
//! A folder that `env.create` made has an instance of its own, where the app can run more than one. A quest's folder, with
//! its copies, stays in the instance its first work was in (`QUESTS`): what was made is on that one's disk alone.
//!
//! It is the same machine the person types into on the server page, and an agent's folder is in the
//! same home folder, so each sees the other's files. Nobody is asked first: a command there reaches
//! its own machine and nothing of the person's (`Mode::Embedded`). A session that runs on the
//! computer itself is never used here.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use chat::Work;
use dry_core::Preferences;
use dry_core::machine::Mode;
use gpui::{App, AsyncApp};
use serde_json::{Value, json};

use super::{MOST_SECONDS, Place, Stands, Whose, environments, instance_of, instance_with, keep, waiting};
use crate::desk::Question;
use crate::sessions::{Session, State, documents, embedded, is_in_another_tab};
use crate::store::Store;
use crate::{host, state, tools};

/// How often a starting instance is looked at, and how often at most: a minute and a half.
const LOOK: Duration = Duration::from_millis(100);
const MOST_LOOKS: usize = 900;
/// The instance each quest's folder is in, by the whole path, in the app's state.
const QUESTS: &str = "quest-instances.json";

/// The instance that the agent of one folder works in.
pub struct Sandbox {
    folder: String,
    /// Whose work it is; none: the person's own.
    whose: Option<Whose>,
    /// Its id; empty until it is ready.
    id: String,
}

impl Sandbox {
    /// Nothing is started yet.
    pub fn of(folder: &str, whose: Whose) -> Sandbox {
        Sandbox { folder: folder.to_string(), whose: Some(whose), id: String::new() }
    }
}

impl Place for Sandbox {
    fn at_rest(&self, work: &Work, cx: &mut App) -> Option<Result<String, String>> {
        let used = self.whose.and_then(|whose| instance_of(whose, cx));
        let stands = stands_in(&self.folder, used, cx);
        if !is_at_rest(&stands) {
            return None;
        }
        let answers = |store: &dyn Store| {
            if matches!(stands, Stands::None) {
                waiting::is_empty(store, &self.folder)?;
            }
            waiting::answer(store, work)
        };
        let came = crate::with_store(cx, answers).and_then(|came| came).transpose()?;
        crate::have_kept(cx);
        Some(came.and_then(|came| came))
    }

    async fn ready(&mut self, cx: &mut AsyncApp) -> Result<String, String> {
        self.id = cx.update(|cx| {
            let used = self.whose.and_then(|whose| instance_of(whose, cx));
            let id = in_use(&self.folder, used, cx)?;
            if let Some(whose) = self.whose {
                keep(whose, cx, |held| held.place = Some((self.folder.clone(), id.clone())));
            }
            if self.whose == Some(Whose::Quest) && crate::with_store(cx, |store| stays_in(store, &self.folder, &id))?? {
                crate::have_kept(cx);
            }
            Ok::<_, String>(id)
        })?;
        let name = running(&self.id, cx).await?;
        self.takes_what_waits(cx).await?;
        Ok(name)
    }

    fn did(&self, work: &Work, answered: &str, cx: &mut App) {
        self.keep(cx, |store| waiting::saw(store, work, answered));
    }

    fn question(&self, _: &Work, _: &mut App) -> Result<Option<Question>, String> {
        Ok(None)
    }

    async fn act(&self, what: &str, given: &Value) -> Result<String, String> {
        // The machine's page has no word for a piece of a file: its shell gives one.
        if what == "piece" {
            let command = chat::desk::piece(given["path"].as_str().unwrap_or_default(), whole(&given["at"]), whole(&given["most"]));
            let given = json!({ "folder": given["folder"], "command": command, "by": "", "seconds": MOST_SECONDS });
            return host::in_instance(&self.id, "run", &given.to_string()).await;
        }
        host::in_instance(&self.id, what, &given.to_string()).await
    }

    async fn let_go(&self, work: &Work) -> Result<(), String> {
        if let Some(by) = work.whose() {
            host::in_instance(&self.id, "halt", &json!({ "by": by }).to_string()).await?;
        }
        Ok(())
    }
}

impl Sandbox {
    /// Write the files that waited for this machine, before anything is done in it. Two may be at it, the
    /// agent and the person beside the chat: one after the other, or an older text could come last.
    async fn takes_what_waits(&self, cx: &mut AsyncApp) -> Result<(), String> {
        while TAKES.swap(true, Ordering::Relaxed) {
            cx.background_executor().timer(LOOK).await;
        }
        let _done = Done;
        let waits = cx.update(|cx| crate::with_store(cx, |store| waiting::waits(store, &self.folder)))??;
        for (path, text) in waits {
            let given = json!({ "folder": self.folder, "path": path, "text": text });
            let came: Value = serde_json::from_str(&self.act("write", &given).await?).map_err(|problem| format!("{path}: what the machine said could not be read: {problem}"))?;
            // (One it refuses is told once and waits no more: it would stand before all that comes after.)
            cx.update(|cx| self.keep(cx, |store| waiting::is_there(store, &self.folder, &path, &text)));
            if came["failed"].as_bool() != Some(false) {
                return Err(format!("nothing was done yet: a file written before the machine ran could not be put there: {}. Write it again under another name, then go on", came["words"].as_str().unwrap_or_default()));
            }
        }
        Ok(())
    }

    /// Keep something of what was done. The work itself is done, so a problem is only told.
    fn keep(&self, cx: &mut App, kept: impl FnOnce(&dyn Store) -> Result<(), String>) {
        if let Err(problem) = crate::with_store(cx, kept).and_then(|kept| kept) {
            crate::report(&format!("an agent's files: {problem}"));
        }
        crate::have_kept(cx);
    }
}

static TAKES: AtomicBool = AtomicBool::new(false);

struct Done;

impl Drop for Done {
    fn drop(&mut self) {
        TAKES.store(false, Ordering::Relaxed);
    }
}

/// It does not run, and nobody else runs it: what is known of its folders is all there is to say.
fn is_at_rest(stands: &Stands) -> bool {
    matches!(stands, Stands::None | Stands::Stopped(_))
}

/// What the person does in this folder, answered as the machine's page answers.
pub async fn persons(folder: &str, what: &str, given: &Value, cx: &mut AsyncApp) -> Result<String, String> {
    let id = match cx.update(|cx| stands(folder, cx)) {
        Stands::Runs(id) => id,
        Stands::InAnotherTab(_) => return Err(embedded::IN_ANOTHER_TAB.to_string()),
        // (One that starts has them in a moment.)
        stands => {
            let answers = |store: &dyn Store| {
                if matches!(stands, Stands::None) {
                    waiting::is_empty(store, folder)?;
                }
                waiting::persons(store, folder, what, given)
            };
            let came = cx.update(|cx| crate::with_store(cx, answers))?;
            cx.update(|cx| crate::have_kept(cx));
            return came;
        }
    };
    let place = Sandbox { folder: folder.to_string(), whose: None, id };
    place.takes_what_waits(cx).await?;
    let came = place.act(what, given).await?;
    if what == "look" {
        let expanded: Vec<String> = given["expanded"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        cx.update(|cx| place.keep(cx, |store| waiting::saw_folder(store, folder, &expanded, &came)));
    }
    Ok(came)
}

fn whole(number: &Value) -> usize {
    number.as_u64().unwrap_or_default() as usize
}

/// For the person: whichever request works in this folder, the instance that one is in.
pub fn stands(folder: &str, cx: &mut App) -> Stands {
    let used = instance_with(folder, cx);
    stands_in(folder, used, cx)
}

/// `used`: the instance that who asks has worked in already.
fn stands_in(folder: &str, used: Option<String>, cx: &mut App) -> Stands {
    if let Err(why) = host::sandbox() {
        return Stands::Nowhere(why);
    }
    let session = match crate::with_store(cx, |store| Ok::<_, String>(its_own(store, folder)?.unwrap_or_else(|| of_all(store, used)))).and_then(|session| session) {
        Ok(Some(session)) => session,
        Ok(None) => return Stands::None,
        Err(why) => return Stands::Nowhere(why),
    };
    match &session.state {
        State::Running => Stands::Runs(session.id),
        State::Asked => Stands::Starting,
        State::Failed(_) if is_in_another_tab(&session) => Stands::InAnotherTab(session.id),
        State::Failed(why) => Stands::Stopped(Some(why.clone())),
        State::Ended(_) | State::Closed => Stands::Stopped(None),
    }
}

fn quests(store: &dyn Store) -> Result<BTreeMap<String, String>, String> {
    let Some(bytes) = store.read_bytes(QUESTS)? else { return Ok(BTreeMap::new()) };
    serde_json::from_slice(&bytes).map_err(|problem| format!("{QUESTS}, where it is written down which instance each quest's files are in, cannot be read: {problem}"))
}

/// This quest's folder is in this instance from now on: whether that is new. One that the person removed is forgotten.
fn stays_in(store: &dyn Store, folder: &str, id: &str) -> Result<bool, String> {
    let (mut quests, main) = (quests(store)?, chat::desk::main_of(folder));
    if quests.get(main).is_some_and(|known| known == id) {
        return Ok(false);
    }
    quests.insert(main.to_string(), id.to_string());
    quests.retain(|_, id| documents::read(store, id).is_ok());
    store.write_bytes(QUESTS, &serde_json::to_vec_pretty(&quests).map_err(|problem| problem.to_string())?)?;
    Ok(true)
}

/// The instance of a folder that `env.create` made, where each has one of its own: none inside when it was
/// not started yet, or the person removed it. Of a quest's, the one its files are in, while that is there. None for any
/// other folder.
fn its_own(store: &dyn Store, folder: &str) -> Result<Option<Option<Session>>, String> {
    if host::ONE_INSTANCE {
        return Ok(None);
    }
    if let Some(made) = environments::in_sandbox(store, folder)? {
        return Ok(Some(made.instance.and_then(|id| documents::read(store, &id).ok())));
    }
    let of_a_quest = quests(store)?.remove(chat::desk::main_of(folder)).and_then(|id| documents::read(store, &id).ok());
    Ok(of_a_quest.map(Some))
}

/// The instance that every other folder is in. The one the agent used in this request stays its own while it runs.
fn of_all(store: &dyn Store, used: Option<String>) -> Option<Session> {
    let own = environments::machines_of_their_own(store);
    let used = used.filter(|id| !own.contains(id)).and_then(|id| documents::read(store, &id).ok());
    used.filter(|session| session.state.alive()).or_else(|| picked(store))
}

/// The id of the instance to work in, asked to start when it does not run.
/// One that another tab runs is not taken from it: only the person does that.
fn in_use(folder: &str, used: Option<String>, cx: &mut App) -> Result<String, String> {
    let (call, id) = crate::with_store(cx, |store| -> Result<_, String> {
        if let Some(own) = its_own(store, folder)? {
            return start_its_own(store, folder, own);
        }
        let call = match of_all(store, used) {
            Some(session) if session.state.alive() => return Ok((None, session.id)),
            Some(session) if is_in_another_tab(&session) => return Err(embedded::IN_ANOTHER_TAB.to_string()),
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

/// The page goes on showing the instance it showed: this one is started beside it.
pub(super) fn start_its_own(store: &dyn Store, folder: &str, own: Option<Session>) -> Result<(Option<(String, Value)>, String), String> {
    let started = Some(("start_session".to_string(), Value::Null));
    match own {
        Some(session) if session.state.alive() => Ok((None, session.id)),
        Some(session) => {
            crate::sessions::opened(store, &session.id)?;
            Ok((started, session.id))
        }
        None => {
            let session = crate::sessions::start_in(store, "shell", Some("embedded"), None)?;
            environments::has_machine(store, folder, &session.id)?;
            Ok((started, session.id))
        }
    }
}

/// The instance the server page has open, else the newest; never one that belongs to one environment.
pub(in crate::sessions) fn picked(store: &dyn Store) -> Option<Session> {
    let own = environments::machines_of_their_own(store);
    let open = state::read_or_new::<Preferences>(store, state::PREFERENCES).view.session;
    let mut instances: Vec<Session> = documents::all(store, &mut Vec::new()).into_iter().filter(|session| session.mode == Mode::Embedded && !own.contains(&session.id)).collect();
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
            State::Failed(why) if is_in_another_tab(&session) => return Err(why.clone()),
            State::Failed(why) => return Err(format!("{} did not start: {why}", session.name())),
            State::Ended(_) | State::Closed => return Err(format!("{} was stopped while it started", session.name())),
        }
    }
    Err(format!("{id} did not start in {} seconds", MOST_LOOKS as u128 * LOOK.as_millis() / 1000))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::super::{Held, begins, ends};
    use super::*;
    use crate::store::Database;

    fn session(store: &dyn Store, number: u32, mode: Mode) -> Session {
        let session = Session { id: format!("shell-{number}"), number, kind: "shell".into(), mode, folder: "/home/user".into(), ran: true, run: None, state: State::Running };
        documents::write(store, &session).unwrap();
        session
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

    /// Two requests, each of its own pane: the person opens another instance between their first commands.
    #[gpui::test]
    fn each_request_stays_in_its_own_instance_until_it_ends_itself(cx: &mut gpui::TestAppContext) {
        // On a system no Linux machine runs on there is no instance to stay in.
        if host::sandbox().is_err() {
            return;
        }
        let root = std::env::temp_dir().join(format!("dry-two-in-use-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        cx.update(|cx| {
            cx.set_global(crate::StateSource::Folder(root.clone()));
            let opens = |id: &str, cx: &mut App| crate::with_store(cx, |store| tools::call(store, "set_preferences", json!({ "session": id })).unwrap()).unwrap();
            crate::with_store(cx, |store| [1, 2].map(|number| session(store, number, Mode::Embedded))).unwrap();
            let works = |request: usize, folder: &str, cx: &mut App| {
                let id = in_use(folder, instance_of(Whose::Chat(request), cx), cx).unwrap();
                keep(Whose::Chat(request), cx, |held: &mut Held| held.place = Some((folder.to_string(), id.clone())));
                id
            };
            begins(1, cx);
            begins(2, cx);
            opens("shell-1", cx);
            assert_eq!(works(1, "/home/user/dev/ada", cx), "shell-1");
            opens("shell-2", cx);
            assert_eq!((works(2, "/home/user/dev/bo", cx), works(1, "/home/user/dev/ada", cx)), ("shell-2".into(), "shell-1".into()));
            ends(2, cx);
            assert_eq!(works(1, "/home/user/dev/ada", cx), "shell-1", "the other's end is none of its own");
            assert_eq!(stands("/home/user/dev/ada", cx), Stands::Runs("shell-1".into()), "and the page beside it shows that one");
            assert_eq!(stands("/home/user/dev/bo", cx), Stands::Runs("shell-2".into()), "with no request, the open one");
            // A quest has none, and takes nobody's.
            keep(Whose::Quest, cx, |held| held.place = None);
            assert_eq!((instance_of(Whose::Quest, cx), instance_of(Whose::Chat(1), cx)), (None, Some("shell-1".into())));
            ends(1, cx);
            assert_eq!(works(1, "/home/user/dev/ada", cx), "shell-2");
            assert_eq!(instance_of(Whose::Chat(1), cx), None, "nothing is kept of one that has ended");
        });
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The person opens another instance while it goes on, or before it goes on another day.
    #[gpui::test]
    async fn a_quest_stays_in_the_instance_its_files_are_in(cx: &mut gpui::TestAppContext) {
        // On a system no Linux machine runs on there is no instance to stay in.
        if host::sandbox().is_err() {
            return;
        }
        let root = std::env::temp_dir().join(format!("dry-quest-instance-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let opens = |id: &str, cx: &mut gpui::TestAppContext| cx.update(|cx| crate::with_store(cx, |store| tools::call(store, "set_preferences", json!({ "session": id })).unwrap()).unwrap());
        cx.update(|cx| {
            cx.set_global(crate::StateSource::Folder(root.clone()));
            crate::with_store(cx, |store| [1, 2].map(|number| session(store, number, Mode::Embedded))).unwrap();
        });
        let works = async |folder: &str, cx: &mut gpui::TestAppContext| {
            let mut place = Sandbox::of(folder, Whose::Quest);
            place.ready(&mut cx.to_async()).await.unwrap();
            place.id
        };
        let (folder, copy) = ("/home/user/quests/shop", "/home/user/quests/shop.copies/shop-1.2/own");
        opens("shell-1", cx);
        assert_eq!(works(folder, cx).await, "shell-1");
        opens("shell-2", cx);
        assert_eq!((works(copy, cx).await, works(folder, cx).await), ("shell-1".into(), "shell-1".into()));
        assert_eq!(works("/home/user/quests/shop-n2", cx).await, "shell-2", "another quest begins in the open one");
        // It does not run now: it is the one that is started, and what it has is not looked for in the other.
        let stops = |cx: &mut App| crate::with_store(cx, |store| documents::write(store, &Session { state: State::Closed, ..documents::read(store, "shell-1").unwrap() }).unwrap()).unwrap();
        cx.update(|cx| {
            stops(cx);
            assert_eq!(stands(copy, cx), Stands::Stopped(None));
            let (call, id) = crate::with_store(cx, |store| start_its_own(store, folder, its_own(store, folder).unwrap().unwrap()).unwrap()).unwrap();
            assert_eq!((call.is_some(), id.as_str()), (true, "shell-1"));
            // The person removed it, with all that was in it.
            crate::with_store(cx, |store| documents::remove(store, "shell-1").unwrap()).unwrap();
        });
        assert_eq!(works(folder, cx).await, "shell-2");
        let _ = std::fs::remove_dir_all(&root);
    }
}
