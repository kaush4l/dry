//! Kept: the instances in one store, seen and steered through the core's
//! `Instances` seam (and the app's `Steered`). It only borrows the store,
//! for as long as the work at hand: the window's press or reload, a
//! `--call`, a browser's `dry.call`, a test, one request on the server's
//! thread (`serve/clients.rs` opens a store for each and lends it here).
//!
//! What each action becomes:
//!
//! | action                    | done as                                  | refused with |
//! |---------------------------|------------------------------------------|--------------|
//! | `Say { id, words }`       | `steer(Say)`                             | `not_found`, `not_now` |
//! | `Stop { id }`             | `steer(Stop)`                            | `not_found`, `not_now` |
//! | `Allow { id, call, yes }` | `steer(Allow)`, only while `call` names the question that waits; who answered is kept | `not_found`, `stale`, `not_now` |
//! | `Again { id }`            | `steer(Again)`                           | `not_found`, `not_now` |
//! | `Shorten { id }`          | `steer(Shorten)`                         | `not_found`, `not_now` |
//! | `Start { engine, words, begin }` | `start_in`, then `steer(Say)` with the words | `bad_request`, `not_now` |
//!
//! Two things are done only at this machine, so they are no action, and no
//! paired device can ask for them: name the model's file at the start, and
//! change the model after (`Steered`).
//!
//! `version` is the highest version any instance was given
//! (`documents::highest_version`): every write gives a new highest one, so
//! it grows with every change, and never shrinks, even when an instance's
//! folder is removed by hand.

use std::collections::BTreeMap;

use dry_core::engine::wire::Growing;
use dry_core::instances::{Action, Begin, Instances, Link, Shown, Status, Summary, Who};
use dry_core::remote::{Code, Problem};

use super::documents::highest_version;
use super::growing;
use super::steered::{KnownHere, Steered};
use super::{NO_LONGER_WAITING, Steer, Whole, all, before, read, start_in, steer};
use crate::host;
use crate::store::Store;

/// The instances kept in a store, for as long as the store is borrowed.
// (`'a`: a `Kept` only borrows the store; it cannot outlive it.)
pub struct Kept<'a> {
    store: &'a dyn Store,
}

// (`Kept<'_>`: the methods are the same whatever store is borrowed, so the
// borrow's name is left out.)
impl Kept<'_> {
    pub fn new(store: &dyn Store) -> Kept<'_> {
        Kept { store }
    }

    /// Do an action, said to come from `by`.
    fn act_as(&self, action: Action, by: &Who) -> Result<String, Problem> {
        match action {
            Action::Say { id, words } => self.steered(&id, Steer::Say(words)),
            Action::Stop { id } => self.steered(&id, Steer::Stop),
            Action::Allow { id, call, yes } => self.allowed(&id, &call, yes, by),
            Action::Again { id } => self.steered(&id, Steer::Again),
            Action::Shorten { id } => self.steered(&id, Steer::Shorten),
            Action::Start { engine, words, begin } => self.started(&engine, words, &begin),
        }
    }

    /// Do what the person asks of an instance that is there.
    fn steered(&self, id: &str, steer_as: Steer) -> Result<String, Problem> {
        read(self.store, id).map_err(|why| Problem::new(Code::NotFound, &why))?;
        steer(self.store, id, steer_as, &host::offered()).map_err(|why| Problem::new(Code::NotNow, &why))
    }

    /// Answer the question an instance asks, only while `call` still names the
    /// question that waits: a yes never reaches one the person was not shown.
    /// `steer` checks that in the same turn as it writes the answer; a
    /// refusal for that reason is `stale`, any other `not_now`.
    fn allowed(&self, id: &str, call: &str, yes: bool, by: &Who) -> Result<String, Problem> {
        read(self.store, id).map_err(|why| Problem::new(Code::NotFound, &why))?;
        let allow = Steer::Allow { call: call.to_string(), yes, by: by.clone() };
        steer(self.store, id, allow, &host::offered()).map_err(|why| match why.ends_with(NO_LONGER_WAITING) {
            true => Problem::new(Code::Stale, &why),
            false => Problem::new(Code::NotNow, &why),
        })
    }

    /// Start a new instance of the engine named, and tell it the words when
    /// there are any.
    fn started(&self, engine: &str, words: Option<String>, begin: &Begin) -> Result<String, Problem> {
        let whole = start_in(self.store, engine, None, begin, &host::offered()).map_err(|why| Problem::new(Code::BadRequest, &why))?;
        let done = started_words(&whole);
        let Some(words) = words.filter(|words| !words.trim().is_empty()) else {
            return Ok(done);
        };
        let said = self.steered(&whole.instance.id, Steer::Say(words))?;
        Ok(format!("{done}; {said}"))
    }
}

impl Instances for Kept<'_> {
    fn list(&self) -> Vec<Summary> {
        // One that cannot be read is left out here; `status` says it.
        all(self.store, &mut Vec::new()).iter().map(|whole| whole.shown().instance).collect()
    }

    fn open(&self, id: &str) -> Option<Shown> {
        let mut shown = read(self.store, id).ok()?.shown();
        // The store has the run; the answer being written is only in memory.
        shown.growing = growing::of(id);
        Some(shown)
    }

    /// An action taken at this app's own window, or by a tool called here.
    fn act(&self, action: Action) -> Result<String, Problem> {
        self.act_as(action, &Who::Here)
    }

    /// An action someone in particular did: who is kept beside their answers.
    fn act_from(&self, action: Action, who: &Who) -> Result<String, Problem> {
        self.act_as(action, who)
    }

    fn version(&self) -> u64 {
        highest_version(self.store)
    }

    fn growing(&self) -> BTreeMap<String, Growing> {
        growing::all()
    }

    fn status(&self) -> Status {
        let mut notes = Vec::new();
        all(self.store, &mut notes);
        Status { link: Link::Here, notes }
    }
}

impl Steered for Kept<'_> {
    /// Always, where instances run at all (not on a phone).
    fn may_start(&self) -> bool {
        host::CANNOT_RUN_HERE.is_none()
    }

    fn kept_here(&self) -> bool {
        true
    }

    fn start(&self, engine: &str, model: Option<&str>, words: Option<&str>, begin: &Begin) -> Result<String, String> {
        let whole = start_in(self.store, engine, model, begin, &host::offered())?;
        let started = started_words(&whole);
        let Some(words) = words else { return Ok(started) };
        self.steered(&whole.instance.id, Steer::Say(words.to_string())).map_err(|problem| format!("{started}, but its first words were not told: {}", problem.error))?;
        Ok(format!("{started}, and told its first words"))
    }

    fn change_model(&self, id: &str, model: &str) -> Result<String, String> {
        steer(self.store, id, Steer::Model(model.to_string()), &host::offered())
    }

    fn known_here(&self, id: &str) -> Option<KnownHere> {
        let whole = read(self.store, id).ok()?;
        let has_a_terminal = super::goes_on_in_a_terminal(&whole);
        let instance = whole.instance;
        let changed = before::changed(self.store, id, || host::files_of(self.store, &instance));
        Some(KnownHere { works_in: instance.works_in, model: instance.model, mode: instance.mode, has_a_terminal, changed })
    }

    fn answered_by(&self, id: &str) -> BTreeMap<String, Who> {
        match read(self.store, id) {
            Ok(whole) => whole.instance.answered_by,
            Err(_) => BTreeMap::new(),
        }
    }
}

/// What starting an instance did, in a sentence: started, or kept with
/// what keeps it from starting.
fn started_words(whole: &Whole) -> String {
    match &whole.instance.failed {
        None => format!("{}: started", whole.instance.id),
        Some(why) => format!("{}: kept, but it cannot start: {why}", whole.instance.id),
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::instances::{ENGINE, heard};
    use crate::store::Database;
    use dry_core::engine::{Heard, Run, Turn};
    use dry_core::instances::Doing;
    use serde_json::json;

    /// A store in memory with the endpoint file `local`, so an instance can start.
    fn store() -> Database {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", b"The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        store
    }

    /// Start `helper-1` and make its model ask to run `wc` in the terminal,
    /// which waits for the person's yes or no. Gives back the question's id.
    fn asking(kept: &Kept, store: &dyn Store) -> String {
        // (`Steered::start(kept, …)`: the interface's `start`, named in full,
        // since this module also has the function `start`.)
        Steered::start(kept, ENGINE, None, None, &Begin::default()).unwrap();
        kept.act(Action::Say { id: "helper-1".into(), words: "Count the lines".into() }).unwrap();
        let asked = read(store, "helper-1").unwrap().want().unwrap();
        let count = json!({ "id": "call-7", "type": "function", "function": { "name": "terminal", "arguments": "{\"command\":\"wc -l notes.txt\"}" } });
        let body = json!({ "choices": [{ "message": { "content": "", "tool_calls": [count] } }] });
        heard(store, "helper-1", &asked, Ok(Heard::Replied { status: 200, body: body.to_string() })).unwrap();
        kept.open("helper-1").unwrap().instance.asks.unwrap().id
    }

    fn words_of(run: &Run) -> Vec<String> {
        let mut said = Vec::new();
        for turn in &run.turns {
            if let Turn::Person { words } = turn {
                said.push(words.clone());
            }
        }
        said
    }

    #[test]
    fn the_kept_instances_are_listed_and_opened_with_their_runs() {
        let store = store();
        let kept = Kept::new(&store);
        assert!(kept.list().is_empty());
        assert_eq!(Steered::start(&kept, ENGINE, None, None, &Begin::default()), Ok("helper-1: started".into()));
        let listed = kept.list();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].id.as_str(), listed[0].doing.clone()), ("helper-1", Doing::Waiting));
        let opened = kept.open("helper-1").unwrap();
        assert_eq!(opened.instance, listed[0]);
        assert!(opened.run.turns.is_empty());
        assert_eq!(kept.open("helper-9"), None);
        assert_eq!(kept.status(), Status { link: Link::Here, notes: Vec::new() });
    }

    #[test]
    fn words_said_through_the_seam_are_kept_in_the_run() {
        let store = store();
        let kept = Kept::new(&store);
        Steered::start(&kept, ENGINE, None, None, &Begin::default()).unwrap();
        let said = kept.act(Action::Say { id: "helper-1".into(), words: "List the folder".into() });
        assert_eq!(said, Ok("helper-1: said".into()));
        assert_eq!(words_of(&read(&store, "helper-1").unwrap().run), ["List the folder"]);
        assert_eq!(kept.open("helper-1").map(|shown| shown.instance.doing), Some(Doing::Thinking));
        let nowhere = kept.act(Action::Say { id: "helper-9".into(), words: "Hi".into() }).unwrap_err();
        assert_eq!((nowhere.code, nowhere.error.as_str()), (Code::NotFound, "helper-9: no instance by that id"));
    }

    #[test]
    fn a_stop_through_the_seam_stops_the_run() {
        let store = store();
        let kept = Kept::new(&store);
        Steered::start(&kept, ENGINE, None, None, &Begin::default()).unwrap();
        kept.act(Action::Say { id: "helper-1".into(), words: "List the folder".into() }).unwrap();
        assert_eq!(kept.act(Action::Stop { id: "helper-1".into() }), Ok("helper-1: stopped".into()));
        assert_eq!(kept.open("helper-1").map(|shown| shown.instance.doing), Some(Doing::Stopped));
    }

    #[test]
    fn a_yes_to_a_call_that_no_longer_waits_is_refused_as_stale() {
        let store = store();
        let kept = Kept::new(&store);
        let call = asking(&kept, &store);
        let before = kept.version();
        let stale = kept.act(Action::Allow { id: "helper-1".into(), call: "call-7".into(), yes: true }).unwrap_err();
        assert_eq!(stale.code, Code::Stale);
        assert_eq!(kept.version(), before, "nothing was changed");
        assert_eq!(kept.act(Action::Allow { id: "helper-1".into(), call, yes: true }), Ok("helper-1: it may run".into()));
        assert_eq!(kept.open("helper-1").map(|shown| shown.instance.doing), Some(Doing::Working { tool: "terminal".into() }));
    }

    #[test]
    fn a_start_through_the_seam_says_the_first_words() {
        let store = store();
        let kept = Kept::new(&store);
        let started = kept.act(Action::Start { engine: ENGINE.into(), words: Some("Hello".into()), begin: Default::default() });
        assert_eq!(started, Ok("helper-1: started; helper-1: said".into()));
        assert_eq!(words_of(&read(&store, "helper-1").unwrap().run), ["Hello"]);
        // A paired device starts one this way: it can name no folder.
        assert_eq!(read(&store, "helper-1").unwrap().instance.works_in, None);
        let unknown = kept.act(Action::Start { engine: "pilot".into(), words: None, begin: Default::default() }).unwrap_err();
        assert_eq!(unknown.code, Code::BadRequest);
    }

    #[test]
    fn the_version_grows_with_every_change() {
        let store = store();
        let kept = Kept::new(&store);
        let empty = kept.version();
        Steered::start(&kept, ENGINE, None, None, &Begin::default()).unwrap();
        let started = kept.version();
        kept.act(Action::Say { id: "helper-1".into(), words: "Hi".into() }).unwrap();
        let said = kept.version();
        Steered::start(&kept, ENGINE, None, None, &Begin::default()).unwrap();
        let second = kept.version();
        assert!(empty < started && started < said && said < second, "{empty} {started} {said} {second}");
        assert_eq!(kept.version(), second, "reading changes nothing");
    }

    #[test]
    fn a_second_yes_to_a_call_already_answered_is_refused_as_stale() {
        let store = store();
        let kept = Kept::new(&store);
        let call = asking(&kept, &store);
        assert_eq!(kept.act(Action::Allow { id: "helper-1".into(), call: call.clone(), yes: true }), Ok("helper-1: it may run".into()));
        let again = kept.act(Action::Allow { id: "helper-1".into(), call, yes: true }).unwrap_err();
        assert_eq!(again.code, Code::Stale);
    }

    #[test]
    fn an_id_given_again_after_its_instance_was_removed_never_has_a_lower_version() {
        let store = store();
        let kept = Kept::new(&store);
        Steered::start(&kept, ENGINE, None, None, &Begin::default()).unwrap();
        for words in ["one", "two", "three"] {
            kept.act(Action::Say { id: "helper-1".into(), words: words.into() }).unwrap();
            kept.act(Action::Stop { id: "helper-1".into() }).unwrap();
        }
        let old = kept.open("helper-1").unwrap().instance.version;
        // Removed by hand: its folder is gone, so its id is free again.
        store.remove_bytes("instances/helper-1/instance.json").unwrap();
        store.remove_bytes("instances/helper-1/run.json").unwrap();
        assert!(kept.list().is_empty());
        assert_eq!(Steered::start(&kept, ENGINE, None, None, &Begin::default()), Ok("helper-1: started".into()));
        let new = kept.open("helper-1").unwrap().instance.version;
        assert!(new > old, "{new} after {old}");
    }

    #[test]
    fn who_answered_a_question_is_kept_beside_the_call() {
        let store = store();
        let kept = Kept::new(&store);
        let call = asking(&kept, &store);
        let from_phone = Action::Allow { id: "helper-1".into(), call: call.clone(), yes: true };
        let phone = Who::Device { id: "d1".into(), name: "dry on a phone".into() };
        assert_eq!(kept.act_from(from_phone, &phone), Ok("helper-1: it may run".into()));
        assert_eq!(kept.answered_by("helper-1").get("call-7"), Some(&phone));
    }

    #[test]
    fn an_answer_given_here_is_kept_as_here() {
        let store = store();
        let kept = Kept::new(&store);
        let call = asking(&kept, &store);
        kept.act(Action::Allow { id: "helper-1".into(), call: call.clone(), yes: false }).unwrap();
        assert_eq!(kept.answered_by("helper-1").get("call-7"), Some(&Who::Here));
    }

    /// A device may call itself anything, `here` too; it is still kept as
    /// that device, never as the window here.
    #[test]
    fn a_device_named_here_is_kept_as_a_device() {
        let store = store();
        let kept = Kept::new(&store);
        let call = asking(&kept, &store);
        let named_here = Who::Device { id: "d2".into(), name: "here".into() };
        kept.act_from(Action::Allow { id: "helper-1".into(), call: call.clone(), yes: true }, &named_here).unwrap();
        assert_eq!(kept.answered_by("helper-1").get("call-7"), Some(&named_here));
    }

    #[test]
    fn again_through_the_seam_tries_a_failed_instance_again() {
        let store = Database::in_memory();
        let kept = Kept::new(&store);
        Steered::start(&kept, ENGINE, None, None, &Begin::default()).unwrap();
        let still = kept.act(Action::Again { id: "helper-1".into() }).unwrap_err();
        assert_eq!(still.code, Code::NotNow);
        assert!(still.error.starts_with("helper-1 still cannot start"), "{}", still.error);
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        assert_eq!(kept.act(Action::Again { id: "helper-1".into() }), Ok("helper-1: trying again".into()));
        let nowhere = kept.act(Action::Again { id: "helper-9".into() }).unwrap_err();
        assert_eq!(nowhere.code, Code::NotFound);
    }
}
