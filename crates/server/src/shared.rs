//! What every request shares: the instances, the devices, the pairing
//! door and the app that runs the server (`Owner`: its start switch, a
//! word when the code changed by itself, and a word when a program on this
//! machine asks the host to stop), and the app's sessions (`Sessions`, in
//! `sessions.rs`) with the two wakes their streams wait on (`wake.rs`):
//! `fed`, told when a session's program wrote, and `looked`, told when the
//! host looked at its documents. Also what lets such a program in (the
//! local token's hash, and the port a request to this machine names), where
//! a device reaches the server and the pin of its key (what an invite
//! carries beside the code), the name the home network knows the machine
//! by (which a link may carry instead of the address, and a request may
//! name: `hosts.rs`), the one folder the app's page is answered from
//! (`web`, read by `static_files.rs`), what one device may do now
//! (`allowed`: its grant, or the person's switches, by the one rule of
//! `grants.rs`), and
//! the two things the server reads from the machine itself, the clock and
//! random bytes, kept here so the parts that decide (`pairing`, `guard`,
//! `local`, `events`) are given them instead.
//!
//! (Java: one object the web server hands to every controller, as a
//! Spring bean would be. Actix gives it to a handler as `web::Data<Shared>`.)

use crate::devices::{Device, Devices};
use crate::grants::{self, Allowed, Global, Wants};
use crate::local::{Asked, Local, is_local};
use crate::pairing::Door;
use crate::sessions::{NoSessions, Sessions};
use crate::chats::{Chats, NoChats};
use crate::thinks::{NoThinks, Thinks};
use crate::voice::{NoVoices, Voices};
use crate::wake::Wake;
use dry_core::instances::Instances;
use dry_core::remote::{Code, Grant, Invite, Pin, Problem, PushTo};
use ring::rand::{SecureRandom, SystemRandom};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Shared {
    /// The server's name, such as `Studio Mac`.
    pub name: String,
    // (`Arc<dyn Instances + Send + Sync>`: any class that implements
    // `Instances`, shared with the window, and safe to use from any thread.)
    pub instances: Arc<dyn Instances + Send + Sync>,
    pub devices: Arc<dyn Devices>,
    pub owner: Arc<dyn Owner>,
    /// The app's sessions: none until `with_sessions` gives them.
    pub sessions: Arc<dyn Sessions>,
    /// What thinks on this machine, for its paired devices: nothing until `with_thinks`.
    pub thinks: Arc<dyn Thinks>,
    /// The app's agents and chats, for its pages: none until `with_chats`.
    pub chats: Arc<dyn Chats>,
    /// What listens and speaks here for them: nothing until `with_voices`.
    pub voices: Arc<dyn Voices>,
    /// Told each time a session's program wrote, its screen changed size
    /// or it ended; and whenever `looked` is. A stream of one session's
    /// output waits on it, and so does a wait.
    pub fed: Wake,
    /// Told each time the host looked at its documents: a session or an
    /// instance may stand differently, a switch may have moved. The stream
    /// of changes waits on it.
    pub looked: Wake,
    /// The pairing code, if one is open.
    door: Mutex<Door>,
    /// What lets a program on this machine in without pairing; `None` when
    /// whoever started the server gave no local token, and nobody is local.
    local: Option<Local>,
    /// The port the server listens on, once it does (0 until then): a
    /// local request names it in its `Host`.
    // (`AtomicU16`: a number the server's thread sets once and every
    // request reads, safely, with no lock.)
    port: AtomicU16,
    /// The address a device reaches the server at, and the pin of the
    /// server's key: with the port and the open code, an invite. `None`
    /// until whoever starts the server says (`shown_at`), and then no
    /// invite is given.
    shown_at: Option<(String, Pin)>,
    /// The name the home network knows this machine by, `studio.local`,
    /// while the server listens there and the machine has one.
    named: Option<String>,
    /// The name a proxy in front answers to at port 443 (`names.rs`, `in_front`).
    front: Option<String>,
    /// The one folder the app's page is answered from (`static_files.rs`);
    /// `None`: no file is served at all. The app may give another while
    /// the server listens (a build it just fetched).
    // (`RwLock`: many requests read it at once; the app writes it rarely.)
    web: RwLock<Option<PathBuf>>,
}

/// What the server asks of the app that runs it, beside its instances and
/// devices. Asked at the moment it matters, so the server keeps no copy
/// that could disagree with the app.
pub trait Owner: Send + Sync {
    /// Whether a device may start a new instance now: the person's switch.
    fn may_start(&self) -> bool;
    /// The pairing code changed without the app asking: a new one after
    /// the fifth wrong try, none after the twentieth, or one used up. The
    /// app shows the code that is really open.
    fn code_changed(&self);
    /// A program on this machine, holding the host's own token, asked the
    /// host to stop (`POST /v1/quit`). The server cannot stop what runs it:
    /// the owner passes the word on to whoever can. An owner that hosts
    /// nothing has nothing to stop, which is what this default does.
    fn quit(&self) {}
    /// The key a browser is to take this app's notices by. An owner that
    /// sends none says so.
    fn push_key(&self) -> Result<String, Problem> {
        Err(Problem::new(Code::NotFound, "This server sends no notices."))
    }
    /// Where a device takes notices from now on; `None`: nowhere.
    fn push_to(&self, _device: &str, _to: Option<PushTo>) -> Result<(), Problem> {
        Err(Problem::new(Code::NotFound, "This server sends no notices."))
    }
    /// Whether a device with no grant may answer an instance's question
    /// now: the person's switch. An owner with no such switch lets them, as
    /// every server did before the switch was asked here; the app that
    /// runs the instances refuses by the same switch itself.
    fn may_answer(&self) -> bool {
        true
    }
}

/// An owner whose switch never moves and who listens for nothing: for
/// tests and the example.
pub struct Fixed {
    pub may_start: bool,
}

impl Owner for Fixed {
    fn may_start(&self) -> bool {
        self.may_start
    }

    fn code_changed(&self) {}
}

impl Shared {
    pub fn new(name: &str, instances: Arc<dyn Instances + Send + Sync>, devices: Arc<dyn Devices>, owner: Arc<dyn Owner>) -> Shared {
        let sessions: Arc<dyn Sessions> = Arc::new(NoSessions);
        Shared { name: name.to_string(), instances, devices, owner, sessions, thinks: Arc::new(NoThinks), chats: Arc::new(NoChats), voices: Arc::new(NoVoices), fed: Wake::new(), looked: Wake::new(), door: Mutex::new(Door::default()), local: None, port: AtomicU16::new(0), shown_at: None, named: None, front: None, web: RwLock::new(None) }
    }

    /// The same, with the app's sessions; from now on the app tells `fed`
    /// each time one of their programs wrote.
    pub fn with_sessions(mut self, sessions: Arc<dyn Sessions>) -> Shared {
        let fed = self.fed.clone();
        sessions.watch(Arc::new(move || fed.tell()));
        self.sessions = sessions;
        self
    }

    /// The same, with what listens and speaks on this machine.
    pub fn with_voices(mut self, voices: Arc<dyn Voices>) -> Shared {
        self.voices = voices;
        self
    }

    /// The same, with the agents and chats its pages keep here.
    pub fn with_chats(mut self, chats: Arc<dyn Chats>) -> Shared {
        self.chats = chats;
        self
    }

    /// The same, with what thinks on this machine.
    pub fn with_thinks(mut self, thinks: Arc<dyn Thinks>) -> Shared {
        self.thinks = thinks;
        self
    }

    /// The host looked at its documents: every stream looks again.
    pub fn host_looked(&self) {
        self.looked.tell();
        self.fed.tell();
    }

    /// The same, letting in a program on this machine that holds the token
    /// `local` was made with.
    pub fn reached_locally(mut self, local: Option<Local>) -> Shared {
        self.local = local;
        self
    }

    /// The same, knowing where a device reaches the server and the pin of
    /// its key, so it can give the invite for the code that is open.
    pub fn shown_at(mut self, address: &str, pin: Pin) -> Shared {
        self.shown_at = Some((address.to_string(), pin));
        self
    }

    /// The same, known on the home network by this name (`studio.local`):
    /// a link may carry it, and a request may name it.
    pub fn known_as(mut self, name: Option<String>) -> Shared {
        self.named = name;
        self
    }

    /// The name the home network knows this machine by, if it has one.
    pub fn named(&self) -> Option<&str> {
        self.named.as_deref()
    }

    /// The same, with a proxy in front that answers to this name.
    pub fn behind(mut self, front: Option<String>) -> Shared {
        self.front = front;
        self
    }

    /// The name of the proxy in front, if there is one.
    pub fn front(&self) -> Option<&str> {
        self.front.as_deref()
    }

    /// The same, answering the app's page from this folder; `None`, from none.
    pub fn serving(self, web: Option<PathBuf>) -> Shared {
        self.serve_web(web);
        self
    }

    /// From now on the app's page is answered from this folder; `None`:
    /// no file is served. Whoever gives the folder answers for what is in
    /// it: every plain file under it is sent to anyone who asks.
    pub fn serve_web(&self, web: Option<PathBuf>) {
        // (A poisoned lock is used as it is: the one value in it is whole.)
        *self.web.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = web;
    }

    /// The folder the app's page is answered from now, if any.
    pub fn web(&self) -> Option<PathBuf> {
        self.web.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The port the server listens on; 0 until it does.
    pub fn port(&self) -> u16 {
        self.port.load(Ordering::SeqCst)
    }

    /// The invite for the code open at `now`, if one is, and not run out:
    /// where the server is, the code, and its pin. `None` too before the
    /// server listens. The server is named by its address, or, for a code
    /// opened to be shown by name, by the name the home network knows it by
    /// (by its address all the same when it has no such name).
    pub fn invite(&self, now: u64) -> Option<Invite> {
        let (address, pin) = self.shown_at.as_ref()?;
        let port = self.port.load(Ordering::SeqCst);
        let door = self.door();
        let open = door.opened(now)?;
        // (Not for a remote control's code asked for by address: another dry checks the pin, and a proxy has a key of its own.)
        if let Some(front) = self.front.as_ref().filter(|_| port != 0 && (open.by_name || open.grants.is_none())) {
            return Some(Invite { address: front.clone(), port: crate::hosts::HTTPS, code: open.code.clone(), pin: *pin });
        }
        let address = match (&self.named, open.by_name) {
            (Some(name), true) => name.clone(),
            _ => address.clone(),
        };
        (port != 0).then(|| Invite { address, port, code: open.code.clone(), pin: *pin })
    }

    /// What the code open at `now` gives whoever trades it, and when it
    /// runs out (seconds since 1970): `None` when no code is open.
    pub fn carried(&self, now: u64) -> Option<(Option<Grant>, u64)> {
        let door = self.door();
        let open = door.opened(now)?;
        Some((open.grants, open.opened_at.saturating_add(crate::pairing::LASTS)))
    }

    /// The server listens on this port now.
    pub fn listens_on(&self, port: u16) {
        // (`Ordering::SeqCst`: every thread sees the change in the same
        // order; the plainest and safest choice.)
        self.port.store(port, Ordering::SeqCst);
    }

    /// Whether a request with these parts is local (`local.rs` has the rules).
    pub fn is_local(&self, asked: &Asked<'_>) -> bool {
        self.local.as_ref().is_some_and(|local| is_local(asked, self.port.load(Ordering::SeqCst), local))
    }

    /// The door, through its lock.
    pub fn door(&self) -> MutexGuard<'_, Door> {
        // (A lock is "poisoned" when a thread stopped while holding it.
        // Every change to the door is whole, so it is used as it is.)
        self.door.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Whether a device may start a new instance now, as the owner says.
    pub fn may_start(&self) -> bool {
        self.owner.may_start()
    }

    /// The person's switches for paired devices, read now from the app.
    pub fn global(&self) -> Global {
        Global { may: self.sessions.may(), may_start: self.owner.may_start(), may_answer: self.owner.may_answer() }
    }

    /// Everything this device may do now: by its grant, or, when it has
    /// none, by the person's switches (`grants::allowed`, the one rule).
    /// `device` is the device as it is kept now, so a grant changed on the
    /// server's own machine counts from the next asking.
    pub fn allowed(&self, device: &Device) -> Allowed {
        grants::allowed(device.grant, || self.global())
    }

    /// `Ok` when this device may do what it asks now; else its refusal.
    pub fn asks(&self, device: &Device, wants: Wants) -> Result<(), Problem> {
        grants::asks(device.grant, || self.global(), wants)
    }
}

/// The time now, in seconds since 1970. A clock set before 1970 reads as 0.
pub fn now() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => since.as_secs(),
        Err(_) => 0,
    }
}

/// `N` random bytes from the system's secure source.
// (`<const N: usize>`: the caller picks the count, `random::<32>()`, and
// gets a fixed array of that size.)
pub fn random<const N: usize>() -> Result<[u8; N], Problem> {
    let mut bytes = [0u8; N];
    match SystemRandom::new().fill(&mut bytes) {
        Ok(()) => Ok(bytes),
        Err(_) => Err(Problem::new(Code::Internal, "The server could not make random bytes. Try again.")),
    }
}
