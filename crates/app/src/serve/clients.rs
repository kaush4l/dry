//! ForClients: this app's kept instances, as the server's clients reach
//! them. Each call opens the store from the shelf, lets a `Kept` do the
//! work on it, and lets the store go. Three rules of the server's own sit
//! on top:
//!
//! - **Start only while the person allows it.** The wish's `may_start`
//!   is read at each start, so the switch on the page counts at once. The
//!   server asks the same (`Owner::may_start`, below) for its hello and its
//!   stream, so there is one switch: the wish.
//! - **Answer a question only while the person allows it.** The wish's
//!   `may_answer` (on unless switched off) is read at each answer. Who
//!   answered is kept beside the call (`Kept::act_from`), and the turn
//!   line on this machine says "allowed from <name> (<id>)".
//! - **A device with a grant is asked of its grant, not of those two
//!   switches.** The phone that is this machine's remote control was let
//!   in to watch only, or as the remote control (`dry_server::grants`, the
//!   one place that decides): the first starts, says and answers nothing,
//!   the second all of it, whatever the switches say. The device is found
//!   by its id in the list kept (`serve/devices.rs`), which only this
//!   machine writes. The server asks the same rule before it calls here;
//!   it is asked here again, so nothing that reaches the instances in a
//!   device's name goes round it.
//! - **Wake the host after every action that reached the instances,
//!   taken or refused there,** and when the server's pairing code changed
//!   by itself (`Owner::code_changed`), so the pairing card shows the code
//!   really open. The server's thread may have written the run (a refusal
//!   can still keep an instance failed), but the host runs the steps
//!   (`hosting/jobs.rs`) and runs them only after it looked. An action
//!   the switches refuse changes nothing, so it wakes nothing. The wake is
//!   a message on a channel the host waits on (`hosting/thread.rs`); the
//!   host then tells the window, which reads the state again.
//! - **Pass on a local program's quit.** The server tells its owner when a
//!   program on this machine, holding the host's own token, asked the host
//!   to stop (`Owner::quit`). Nothing here can stop the host: the word goes
//!   on a channel to whoever started it (`hosting::Setup::quit`).
//!
//! ```text
//!   phone ── say ──► server thread ──► ForClients.act_from ──► shelf.open() ──► Kept ──► store
//!                                            └── wake ──► the host looks ──► the next step starts
//! ```
//!
//! A store that cannot be opened is said, never a crash: an empty list, no
//! instance, an `internal` refusal, and the reason in `status().notes`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use dry_core::engine::Seen;
use dry_core::engine::artifact::Kind;
use dry_core::engine::wire::Growing;
use dry_core::instances::{Action, Drawn, Instances, Link, Shown, Status, Summary, Who};
use dry_core::remote::{Code, Grant, Problem, PushTo};
use dry_server::Owner;
use dry_server::grants::{self, Global, Wants};

use crate::instances::{self, growing};
use crate::instances::kept::Kept;
use crate::instances::pictures::{self, Place};
use crate::instances::seeing::{self, Looking};
use crate::network;
use crate::store::shelf::Shelf;

/// The kept instances, as the server's clients see and steer them.
pub struct ForClients {
    shelf: Arc<dyn Shelf>,
    /// Told after every action, so the host carries on.
    wake: Sender<()>,
    /// Told when a local program asks the host to stop; `None` where there
    /// is no host to stop.
    quit: Option<Sender<()>>,
}

impl ForClients {
    pub fn new(shelf: Arc<dyn Shelf>, wake: Sender<()>) -> ForClients {
        ForClients { shelf, wake, quit: None }
    }

    /// The same, telling `quit` when a program on this machine asks the
    /// host to stop.
    pub fn telling_of_quit(mut self, quit: Sender<()>) -> ForClients {
        self.quit = Some(quit);
        self
    }

    /// Open the store, give the kept instances in it to `work`, and give
    /// back what `work` gave; `Err` when the store cannot be opened.
    // (`impl FnOnce(&Kept) -> R`: any function of a `Kept`, called once,
    // as a Java `Function<Kept, R>`.)
    fn with_kept<R>(&self, work: impl FnOnce(&Kept) -> R) -> Result<R, String> {
        let store = self.shelf.open()?;
        Ok(work(&Kept::new(store.as_ref())))
    }

    fn look_at_pictures(&self, id: &str) {
        let Ok(store) = self.shelf.open() else { return };
        let place = instances::read(store.as_ref(), id).ok().and_then(|one| Place::of(store.as_ref(), &one.instance));
        if let Some(place) = place {
            place.look_here();
        }
    }

    /// The wish as it is now. One that cannot be read allows nothing.
    fn wish(&self) -> Option<network::Wish> {
        let store = self.shelf.open().ok()?;
        network::wish(store.as_ref()).ok()
    }

    /// Refused, else `None`: by the grant of the device that asks, when
    /// it has one; by the person's switches otherwise (a device with no
    /// grant, and an action with no device named). The rule is the
    /// server's own (`grants::asks`).
    fn refused(&self, action: &Action, who: &Who) -> Option<Problem> {
        let grant = match who {
            Who::Device { id, .. } => self.grant_of(id),
            Who::Here => None,
        };
        // A device names a folder only for a program with its own tools: dry's own agents ask nobody before they
        // write in the folder they have, so theirs is picked on this machine.
        if let (Who::Device { .. }, Action::Start { begin, .. }) = (who, action)
            && !begin.is_empty()
            && !self.is_as_the_person(action)
        {
            return Some(Problem::new(Code::BadRequest, "Another device picks a folder, a way of asking or a model only for a program with its own tools."));
        }
        let mut wants = grants::wanted_by(action);
        if matches!(who, Who::Device { .. }) && self.is_as_the_person(action) {
            wants = Wants::WorkAsYou;
        }
        // (With no device named it is the person at this machine, who works as themselves.)
        if matches!(who, Who::Here) && wants == Wants::WorkAsYou {
            wants = Wants::StartInstances;
        }
        grants::asks(grant, || self.global(), wants).err()
    }

    /// Whether this starts, or moves on, a run whose program works with its
    /// own tools: that can do here what the person can in a terminal. A stop
    /// is anybody's who may steer. One that cannot be read is taken for one.
    fn is_as_the_person(&self, action: &Action) -> bool {
        let Ok(store) = self.shelf.open() else { return true };
        let id = match action {
            Action::Start { engine, .. } => return instances::engine_named(store.as_ref(), engine).is_ok_and(|engine| engine.has_its_own()),
            Action::Say { id, .. } | Action::Allow { id, .. } | Action::Again { id } => id,
            Action::Stop { .. } | Action::Shorten { .. } => return false,
        };
        instances::read(store.as_ref(), id).is_ok_and(|one| one.has_its_own(store.as_ref()))
    }

    /// The grant of the paired device with this id, as the list keeps it
    /// now. None when it has none, and when it is not in the list.
    fn grant_of(&self, id: &str) -> Option<Grant> {
        let store = self.shelf.open().ok()?;
        let devices = super::devices::read(store.as_ref()).ok()?;
        devices.into_iter().find(|device| device.id == id)?.grant
    }

    /// The person's switches for the instances, read now from the wish;
    /// those for the sessions are not asked here.
    fn global(&self) -> Global {
        let wish = self.wish();
        Global { may: Default::default(), may_start: wish.as_ref().is_some_and(|wish| wish.may_start), may_answer: wish.as_ref().is_some_and(|wish| wish.may_answer) }
    }
}

/// What a run keeps in front of itself, without what a device may be refused otherwise: a terminal's screen, and what
/// else runs.
fn for_a_device(mut seen: Seen) -> Seen {
    seen.artifacts.retain(|one| !matches!(one.kind, Some(Kind::Terminal | Kind::Sessions)));
    seen
}

impl Instances for ForClients {
    fn list(&self) -> Vec<Summary> {
        self.with_kept(|kept| kept.list()).unwrap_or_default()
    }

    fn open(&self, id: &str) -> Option<Shown> {
        // (`.ok().flatten()`: no store and no such instance both read as none.)
        self.with_kept(|kept| kept.open(id)).ok().flatten()
    }

    /// An action with no device named: as one taken on this machine.
    fn act(&self, action: Action) -> Result<String, Problem> {
        self.act_from(action, &Who::Here)
    }

    fn act_from(&self, action: Action, who: &Who) -> Result<String, Problem> {
        if let Some(refused) = self.refused(&action, who) {
            return Err(refused);
        }
        let done = match self.with_kept(|kept| kept.act_from(action, who)) {
            Ok(done) => done,
            Err(why) => Err(Problem::new(Code::Internal, format!("The app's state could not be opened: {why}"))),
        };
        // Taken or refused, the run may have been written. A send fails
        // only when the window stopped listening: nothing to tell.
        let _ = self.wake.send(());
        done
    }

    /// A device that may read the run may see what it drew: here one asks for it.
    fn drawn(&self, id: &str) -> Vec<Drawn> {
        self.look_at_pictures(id);
        pictures::drawn(id)
    }

    fn artifacts(&self, id: &str) -> Seen {
        let Ok(store) = self.shelf.open() else { return Seen::default() };
        let looking = instances::read(store.as_ref(), id).ok().and_then(|one| Looking::at(store.as_ref(), &one.instance, &[]).ok().flatten());
        for_a_device(looking.map(|looking| looking.seen(seeing::now())).unwrap_or_default())
    }

    fn drawn_one(&self, id: &str, key: &str) -> Option<Drawn> {
        if pictures::drawn_one(id, key).is_none() {
            self.look_at_pictures(id);
        }
        pictures::drawn_one(id, key)
    }

    fn version(&self) -> u64 {
        self.with_kept(|kept| kept.version()).unwrap_or_default()
    }

    /// From memory, without opening the store: each client's stream asks
    /// this four times a second.
    fn growing(&self) -> BTreeMap<String, Growing> {
        growing::all()
    }

    fn status(&self) -> Status {
        match self.with_kept(|kept| kept.status()) {
            Ok(status) => status,
            Err(why) => Status { link: Link::Here, notes: vec![format!("The app's state could not be opened: {why}")] },
        }
    }
}

/// The server's owner: its start switch is the wish's, read at the moment
/// it is asked; a code changed by itself wakes the window; a local
/// program's quit is passed on to whoever started the host.
impl Owner for ForClients {
    fn push_key(&self) -> Result<String, Problem> {
        self.shelf.open().and_then(|store| super::push::key(store.as_ref())).map_err(|why| Problem::new(Code::Internal, why))
    }

    fn push_to(&self, device: &str, to: Option<PushTo>) -> Result<(), Problem> {
        self.shelf.open().and_then(|store| super::push::keep(store.as_ref(), device, to)).map_err(|why| Problem::new(Code::BadRequest, why))?;
        // The host looks now, so that the next thing that happens is news to this device.
        let _ = self.wake.send(());
        Ok(())
    }

    fn may_start(&self) -> bool {
        self.wish().is_some_and(|wish| wish.may_start)
    }

    fn code_changed(&self) {
        // Fails only when the window stopped listening: nothing to tell.
        let _ = self.wake.send(());
    }

    /// The wish's switch, read at the moment it is asked, as `may_start` is.
    fn may_answer(&self) -> bool {
        self.wish().is_some_and(|wish| wish.may_answer)
    }

    fn quit(&self) {
        // Fails only when whoever started the host is gone: it is stopping.
        if let Some(quit) = &self.quit {
            let _ = quit.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::ENGINE;
    use crate::store::shelf::InMemory;
    use std::sync::mpsc::channel;

    fn shelf() -> Arc<InMemory> {
        let shelf = Arc::new(InMemory::new());
        let model = b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";
        shelf.open().unwrap().write_bytes("models/local.md", model).unwrap();
        shelf
    }

    #[test]
    fn a_device_is_sent_the_plan_and_no_terminals_screen() {
        let one = |kind| dry_core::engine::artifact::Artifact { name: "a".into(), kind, about: String::new(), body: "words".into() };
        let all = Seen { artifacts: [None, Some(Kind::File), Some(Kind::Terminal), Some(Kind::Sessions), Some(Kind::Clock)].map(one).to_vec() };
        let sent: Vec<_> = for_a_device(all).artifacts.into_iter().map(|one| one.kind).collect();
        assert_eq!(sent, [None, Some(Kind::File), Some(Kind::Clock)]);
    }

    /// The next thing that happens is news to it only where the host has a stand to hold it against.
    #[test]
    fn a_device_that_wants_notices_makes_the_host_look() {
        let (wake, woken) = channel();
        let clients = ForClients::new(shelf(), wake);
        let to = |endpoint: &str| Some(PushTo { endpoint: endpoint.into(), p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(), auth: "BTBZMqHH6r4Tts7J_aSIgg".into() });
        assert!(Owner::push_to(&clients, "d1", to("http://nowhere")).is_err());
        assert_eq!(woken.try_iter().count(), 0);
        Owner::push_to(&clients, "d1", to("https://web.push.apple.com/one")).unwrap();
        assert_eq!(woken.try_iter().count(), 1);
    }

    #[test]
    fn a_client_may_start_an_instance_only_while_the_person_allows_it() {
        let shelf = shelf();
        let (wake, woken) = channel();
        let clients = ForClients::new(shelf.clone(), wake);
        let start = || Action::Start { engine: ENGINE.into(), words: None, begin: Default::default() };
        assert_eq!(clients.act(start()).unwrap_err().code, Code::StartOff);
        assert!(clients.list().is_empty());
        network::allow_starting(shelf.open().unwrap().as_ref(), true).unwrap();
        assert_eq!(clients.act(start()), Ok("helper-1: started".into()));
        assert_eq!(clients.list().len(), 1);
        assert_eq!(woken.try_iter().count(), 1, "only the action taken woke the window");
    }

    #[test]
    fn the_server_reads_the_start_switch_from_the_wish_and_a_changed_code_wakes_the_window() {
        let shelf = shelf();
        let (wake, woken) = channel();
        let clients = ForClients::new(shelf.clone(), wake);
        assert!(!Owner::may_start(&clients));
        network::allow_starting(shelf.open().unwrap().as_ref(), true).unwrap();
        assert!(Owner::may_start(&clients), "at once, with no reload between");
        clients.code_changed();
        assert_eq!(woken.try_iter().count(), 1);
    }

    #[test]
    fn a_local_programs_quit_is_passed_on_to_whoever_started_the_host() {
        let (wake, woken) = channel();
        let (quit, asked) = channel();
        let clients = ForClients::new(shelf(), wake.clone()).telling_of_quit(quit);
        Owner::quit(&clients);
        assert_eq!((asked.try_iter().count(), woken.try_iter().count()), (1, 0), "a quit is not a wake");
        // With no host to stop, and with one that is gone, it is let go.
        Owner::quit(&ForClients::new(shelf(), wake.clone()));
        drop(asked);
        Owner::quit(&clients);
    }

    #[test]
    fn an_action_from_a_client_is_kept_and_wakes_the_window() {
        let shelf = shelf();
        let (wake, woken) = channel();
        let clients = ForClients::new(shelf.clone(), wake);
        network::allow_starting(shelf.open().unwrap().as_ref(), true).unwrap();
        clients.act(Action::Start { engine: ENGINE.into(), words: None, begin: Default::default() }).unwrap();
        let before = clients.version();
        assert_eq!(clients.act(Action::Say { id: "helper-1".into(), words: "Hi".into() }), Ok("helper-1: said".into()));
        assert!(clients.version() > before);
        assert_eq!(clients.open("helper-1").map(|shown| shown.instance.last), Some("Hi".into()));
        assert_eq!(woken.try_iter().count(), 2);
        assert_eq!(clients.act(Action::Stop { id: "helper-9".into() }).unwrap_err().code, Code::NotFound);
    }

    #[test]
    fn a_refused_action_still_wakes_the_window() {
        // A refusal past the switches may have written the run (one kept
        // failed), so the window is told either way.
        let shelf = shelf();
        let (wake, woken) = channel();
        let clients = ForClients::new(shelf, wake);
        assert_eq!(clients.act(Action::Stop { id: "helper-9".into() }).unwrap_err().code, Code::NotFound);
        assert_eq!(woken.try_iter().count(), 1);
    }

    #[test]
    fn a_device_answers_only_while_the_person_allows_it_and_its_name_is_kept() {
        let shelf = shelf();
        let (wake, _woken) = channel();
        let clients = ForClients::new(shelf.clone(), wake);
        let store = shelf.open().unwrap();
        crate::instances::start(store.as_ref(), ENGINE, None, &crate::host::offered()).unwrap();
        drop(store);
        let answer = || Action::Allow { id: "helper-1".into(), call: "call-1".into(), yes: true };
        network::allow_answering(shelf.open().unwrap().as_ref(), false).unwrap();
        let phone = Who::Device { id: "d1".into(), name: "phone".into() };
        let off = clients.act_from(answer(), &phone).unwrap_err();
        assert_eq!(off.error, "Answering an instance's question from another device is switched off on the server.");
        assert_eq!(off.code, Code::AnswerOff);
        network::allow_answering(shelf.open().unwrap().as_ref(), true).unwrap();
        // On again, the answer reaches the instance, which asks nothing yet.
        assert_eq!(clients.act_from(answer(), &phone).unwrap_err().code, Code::Stale);
    }

    #[test]
    fn a_device_with_a_grant_is_asked_of_its_grant_and_of_neither_switch() {
        use dry_server::{Device, Devices as _};
        let shelf = shelf();
        let (wake, _woken) = channel();
        let clients = ForClients::new(shelf.clone(), wake.clone());
        // (A store is opened for one piece of work and let go, as everywhere:
        // one held here would keep the next from opening.)
        let switch = |start: bool, answer: bool| {
            let store = shelf.open().unwrap();
            network::allow_starting(store.as_ref(), start).unwrap();
            network::allow_answering(store.as_ref(), answer).unwrap();
        };
        crate::instances::start(shelf.open().unwrap().as_ref(), ENGINE, None, &crate::host::offered()).unwrap();
        // Three devices in the list kept: one that watches, one that is the
        // remote control, and one paired the ordinary way.
        let devices = super::super::devices::KeptDevices::new(shelf.clone(), wake);
        let device = |id: &str, grant: Option<Grant>| Device { id: id.into(), name: format!("phone {id}"), hash: format!("hash-{id}"), paired: 1, seen: 1, remote: grant.is_some(), grant };
        for (id, grant) in [("d1", Some(Grant::Watch)), ("d2", Some(Grant::Control)), ("d3", None)] {
            devices.add(device(id, grant)).unwrap();
        }
        let who = |id: &str| Who::Device { id: id.into(), name: format!("phone {id}") };
        let every = || {
            vec![
                Action::Start { engine: ENGINE.into(), words: None, begin: Default::default() },
                Action::Say { id: "helper-1".into(), words: "hi".into() },
                Action::Stop { id: "helper-1".into() },
                Action::Again { id: "helper-1".into() },
                Action::Shorten { id: "helper-1".into() },
                Action::Allow { id: "helper-1".into(), call: "call-1".into(), yes: true },
            ]
        };
        let refused_for_who_asks = |id: &str, action: Action| clients.act_from(action, &who(id)).err().map(|problem| problem.code).filter(|code| matches!(code, Code::WatchOnly | Code::StartOff | Code::AnswerOff));

        // The person's two switches on: the watching one does none of it all the same.
        switch(true, true);
        let before = clients.version();
        for action in every() {
            assert_eq!(refused_for_who_asks("d1", action.clone()), Some(Code::WatchOnly), "{action:?}");
        }
        assert_eq!((clients.version(), clients.list().len()), (before, 1), "nothing a watching device asked reached an instance");

        // Both switches off: the remote control does all of it; the
        // ordinary device is refused what each switch stands before, in
        // the words it always was, and steers as it always did.
        switch(false, false);
        for action in every() {
            assert_eq!(refused_for_who_asks("d2", action.clone()), None, "{action:?}");
        }
        assert_eq!(clients.list().len(), 2, "the remote control started one");
        let ordinary: Vec<Option<Code>> = every().into_iter().map(|action| refused_for_who_asks("d3", action)).collect();
        assert_eq!(ordinary, [Some(Code::StartOff), None, None, None, None, Some(Code::AnswerOff)]);
        // A device that is not in the list (removed a moment ago) has no
        // grant to be asked of: the switches decide, as for an ordinary one.
        assert_eq!(refused_for_who_asks("d9", Action::Start { engine: ENGINE.into(), words: None, begin: Default::default() }), Some(Code::StartOff));
        // The server asks the same switch of the same wish, for a device with no grant.
        assert!(!Owner::may_answer(&clients));
        switch(false, true);
        assert!(Owner::may_answer(&clients), "at once, with no reload between");
    }

    /// A program with its own tools can do what the person can in a
    /// terminal: only the remote control starts one or moves one on, and
    /// whoever may steer may still stop it.
    #[test]
    fn only_the_remote_control_starts_or_moves_on_a_program_with_its_own_tools() {
        use dry_server::{Device, Devices as _};
        let shelf = shelf();
        let (wake, _woken) = channel();
        let clients = ForClients::new(shelf.clone(), wake.clone());
        network::allow_starting(shelf.open().unwrap().as_ref(), true).unwrap();
        network::allow_answering(shelf.open().unwrap().as_ref(), true).unwrap();
        let devices = super::super::devices::KeptDevices::new(shelf.clone(), wake);
        for (id, grant) in [("control", Some(Grant::Control)), ("plain", None)] {
            devices.add(Device { id: id.into(), name: id.into(), hash: format!("hash-{id}"), paired: 1, seen: 1, remote: grant.is_some(), grant }).unwrap();
        }
        let by = |id: &str, action: Action| clients.act_from(action, &Who::Device { id: id.into(), name: id.into() }).map_err(|why| why.code);
        let start = || Action::Start { engine: "coder".into(), words: None, begin: Default::default() };
        assert_eq!(by("plain", start()), Err(Code::ControlOnly), "though anyone may start an instance");
        assert_eq!(by("control", start()), Ok("coder-1: started".into()));
        let id = || "coder-1".to_string();
        for action in [Action::Say { id: id(), words: "hi".into() }, Action::Allow { id: id(), call: "c".into(), yes: true }, Action::Again { id: id() }] {
            assert_eq!(by("plain", action.clone()), Err(Code::ControlOnly), "{action:?}");
        }
        assert_ne!(by("plain", Action::Stop { id: id() }), Err(Code::ControlOnly));
        assert!(by("control", Action::Say { id: id(), words: "hi".into() }).is_ok());
        // A plain engine is started as before, and in a folder of the person's by no device.
        assert_eq!(by("plain", Action::Start { engine: ENGINE.into(), words: None, begin: Default::default() }), Ok("helper-2: started".into()));
        let theirs = || Action::Start { engine: ENGINE.into(), words: None, begin: dry_core::instances::Begin::in_folder(&std::env::temp_dir().to_string_lossy()) };
        assert_eq!([by("plain", theirs()), by("control", theirs())], [Err(Code::BadRequest), Err(Code::BadRequest)]);
    }
}
