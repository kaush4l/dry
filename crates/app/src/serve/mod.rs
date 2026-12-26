//! Serve: this app as a server. The person's wish (`network::Wish`, kept in
//! the store by the tools) says what the server should be; each time the
//! host looks (`hosting/`), `Serving::keep_up` compares it with the server
//! held and makes the two agree. No window is needed: the window only
//! shows what `Serving::shown` says (`card`).
//!
//! ```text
//!   tool (serve, pair_device, allow_starting, allow_answering, allow_typing, …) ──► server/wish.json
//!   tool (grant_device, forget_device) ──► server/devices.json, which the server reads at every request
//!                                                      │
//!   the host looks ──► keep_up ──► moves(wish, held) ──► start / stop / open a code / close it
//!                  └─► looked ──► the server's open streams look again
//!                                                      │
//!   server thread ── action from a client, or the code changed ──► wake ──► the host looks, and tells the window
//!   server thread ── a program on this machine asked the host to stop ──► quit ──► whoever started the host
//!   server thread ── a tool called, a session opened or stopped ──► looks ──► the host looks, then the answer goes
//! ```
//!
//! While a host runs, its server always listens: one listener, on one
//! address.
//!
//! | the wish | it listens on                                  | who reaches it |
//! |----------|------------------------------------------------|----------------|
//! | off      | `127.0.0.1`, a port the system picks           | programs on this machine: the command line, with the token of the host's own file (`hosting/local.rs`) |
//! | on       | every address of this machine, the wish's port | those, and the devices on the home network |
//!
//! Every address includes this machine's own, so one listener serves both,
//! and switching the server on or off stops it and starts it again on the
//! other address. Off, the port is the system's choice and not the wish's:
//! nobody but a program that reads the host's file needs to know it, and a
//! second host (another state folder, a test) then never finds it taken.
//! On, when the wished port cannot be listened on, the server still starts
//! for this machine alone, and the card says why the devices cannot reach it.
//!
//! Whether a device may start an instance is not held here: the server
//! asks `ForClients` at every start and hello, and it reads the wish then,
//! so the switch on the page is the one source of truth. A new port or
//! name is taken by stopping the server and starting it again.
//!
//! | file          | its one job |
//! |---------------|-------------|
//! | `mod.rs`      | `Serving` (the server held), `moves` (decides), `keep_up` (does), `card` (shows) |
//! | `clients.rs`  | `ForClients`: the kept instances as clients reach them |
//! | `sessions.rs` | `ForSessions`: the sessions' terminals as clients reach them, behind the person's switches |
//! | `chats.rs`    | the agents and chats here, which are those of the pages it serves too |
//! | `devices.rs`  | `KeptDevices`: the devices allowed in, kept in the store |
//! | `identity.rs` | the server's certificate and key, made once and kept |
//! | `push.rs`     | notices sent to a paired device whose page is closed |
//! | `web.rs`      | where the app's page for phones is: the folder the server answers it from, and the ones that are never it |
//! | `web_fetch.rs` | that page fetched once from the published site, checked file by file, and kept |
//!
//! The server answers the app's page for phones from one folder (`web.rs`
//! says which). It is asked at every look and given to the server held
//! when it is another: so a build fetched while the server listens is
//! served from the next request, with no restart.
//!
//! Only a host holds a `Serving`; `--check`, `--call` and a second window
//! on the same state start none, so for them no server runs. A stopped
//! server leaves no thread behind (`Listening::stop` waits for it), and
//! the host stops its server as it stops.

pub mod chats;
pub mod clients;
pub mod devices;
pub mod identity;
pub mod push;
pub mod sessions;
pub mod thinks;
pub mod voice;
pub mod web;
pub mod web_fetch;

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use dry_core::remote::Pin;
use dry_server::{Listening, Local, Setup};

use crate::hosting::Looks;
use crate::network::{Invited, ServerCard, Wish, wish};
use crate::store::Store;
use crate::store::shelf::{Shelf, StateFolder};
use crate::tools::seconds_now;
use clients::ForClients;
use devices::KeptDevices;
use sessions::ForSessions;

/// How long a pairing code lasts on the server (5 minutes). "Pair a device"
/// left open across a restart is not opened again once it is older.
const CODE_LASTS: u64 = 5 * 60;

/// The server a host holds: for this machine alone until the wish says on.
pub struct Serving {
    shelf: Arc<dyn Shelf>,
    /// The state folder: a fetched page for phones is kept in it (`web.rs`).
    state: PathBuf,
    /// The addresses it listens on while the wish is on: every one of this
    /// machine's (the home network reaches it), or this machine's own only.
    listen: IpAddr,
    /// What lets a program on this machine in without pairing: what the
    /// server keeps of the host's token. `None`: nobody is local.
    local: Option<Local>,
    /// Told when such a program asks the host to stop.
    quit: Sender<()>,
    /// How the server's thread has the host look, after it wrote
    /// something for the host to start or stop.
    looks: Looks,
    /// The server, while it listens.
    running: Option<Listening>,
    /// What the host last made the server: see `Held`.
    held: Held,
    pushes: push::Pushes,
}

/// What a server card shows of the server a host holds, as plain data: the
/// window reads it from the host, and never reaches the server itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Where devices reach it, `192.168.1.20:8443`, while it listens for them.
    pub listening: Option<String>,
    /// The port programs on this machine reach it on, while it listens at
    /// all: for them alone, or for the devices too.
    pub local: Option<u16>,
    /// The pairing code open now, if one is.
    pub invite: Option<Invited>,
    /// The wish a start failed for, and why.
    pub failed: Option<(Wish, String)>,
}

/// What the host made the server, as plain data, for `moves` to compare
/// with the wish.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Held {
    pub listening: bool,
    /// Whether it listens for other devices too (it started while the wish
    /// was on), or for this machine alone.
    pub open: bool,
    /// The wish's port and name it started with, while it listens. For this
    /// machine alone it listens on a port of the system's choosing instead.
    pub port: u16,
    pub name: String,
    /// The wish's pairing time a code was opened for.
    pub code_for: Option<u64>,
    /// The wish a start failed for, and why: not tried again until the
    /// wish changes, so a busy port is not tried at every look.
    pub failed: Option<(Wish, String)>,
}

/// One thing to do to the server.
#[derive(Clone, Debug, PartialEq)]
pub enum Move {
    /// Start listening: for other devices too (`open`), or for this
    /// machine alone.
    Start { open: bool },
    Stop,
    /// Open a new pairing code, for the wish's pairing time given.
    OpenCode(u64),
    CloseCode,
}

/// What to do so the server is as the wish says, from what is held now.
/// Decides only. `now` is in seconds since 1970.
pub fn moves(wish: &Wish, held: &Held, now: u64) -> Vec<Move> {
    // (`is_some_and`: there is one, and it passes the test.)
    let failed_before = held.failed.as_ref().is_some_and(|(failed, _)| failed == wish);
    // Nothing could be started for this very wish: not tried again until
    // the wish changes, so a broken identity is not tried at every look.
    if failed_before && !held.listening {
        return Vec::new();
    }
    // For other devices too when the wish is on; but after a start that
    // failed for this wish (a busy port), for this machine alone.
    let open = wish.on && !failed_before;
    // A server listens with the address, port and name it started with: a
    // new one of any is taken by starting it again.
    let as_wished = held.listening && held.open == open && held.name == wish.name && (!open || held.port == wish.port);
    let mut moves = Vec::new();
    if held.listening && !as_wished {
        moves.push(Move::Stop);
    }
    if !as_wished {
        // A new server starts with no code open.
        moves.push(Move::Start { open });
    }
    let code_for = if as_wished { held.code_for } else { None };
    // (`saturating_add`: an addition that stops at the largest number
    // instead of wrapping round.)
    match wish.pairing {
        // A code is for a device, so only a server that devices reach opens one.
        Some(opened) if open && code_for != Some(opened) && now < opened.saturating_add(CODE_LASTS) => moves.push(Move::OpenCode(opened)),
        None if code_for.is_some() => moves.push(Move::CloseCode),
        _ => {}
    }
    moves
}

impl Serving {
    /// A server for the state folder, not listening until the host first
    /// looks. `listen`: the addresses it listens on while the wish is on.
    /// `local`: what it keeps of the host's own token. `quit`: told when a
    /// program holding that token asks the host to stop. `looks`: how its
    /// thread has the host look.
    pub fn new(folder: PathBuf, listen: IpAddr, local: Option<Local>, quit: Sender<()>, looks: Looks) -> Serving {
        Serving { shelf: Arc::new(StateFolder { folder: folder.clone() }), state: folder, listen, local, quit, looks, running: None, held: Held::default(), pushes: Default::default() }
    }

    /// The host has looked at its documents: the server's open streams
    /// look again, at once, at what each device may see and at what
    /// changed (a session started or ended, a switch moved).
    pub fn looked(&mut self, store: &dyn Store) {
        self.pushes.look(store, &self.shelf);
        if let Some(running) = &self.running {
            running.looked();
        }
    }

    /// Make the server as the wish in `store` says. `wake` is told by the
    /// server's thread after a client acted, or its code changed by itself.
    /// What cannot be done is kept, and the card says it; it is also given
    /// back as a sentence for the host to say.
    pub fn keep_up(&mut self, store: &dyn Store, wake: &Sender<()>) -> Result<(), String> {
        let wish = wish(store).map_err(|problem| format!("the server's wish was not read: {problem}"))?;
        for one in moves(&wish, &self.held, seconds_now()) {
            self.make(store, &wish, one, wake).map_err(|problem| format!("the server: {problem}"))?;
        }
        self.keep_the_page_up();
        Ok(())
    }

    /// The folder the app's page for phones is answered from now (`web.rs`
    /// decides, from `DRY_WEB` and what was fetched); `None`: from none.
    fn page(&self) -> Option<PathBuf> {
        web::from(&self.state, web::named().as_deref()).folder()
    }

    /// Give the server held the folder its page is in now, when that is
    /// another than it has: a build fetched, or removed, since the last look.
    fn keep_the_page_up(&self) {
        let Some(running) = &self.running else { return };
        let page = self.page();
        if running.web() != page {
            running.serve_web(page);
        }
    }

    /// Do one move.
    fn make(&mut self, store: &dyn Store, wish: &Wish, one: Move, wake: &Sender<()>) -> Result<(), String> {
        match one {
            Move::Start { open } => self.start(store, wish, open, wake),
            Move::Stop => {
                self.stop();
                Ok(())
            }
            Move::OpenCode(opened) => {
                let running = self.running.as_ref().ok_or("it does not listen, so no code can be opened")?;
                // What the person chose when they asked for the code: an
                // ordinary pairing, or a remote control with its grant.
                running.open_code_as(seconds_now(), wish.pairing_as, wish.pairing_by_name)?;
                self.held.code_for = Some(opened);
                Ok(())
            }
            Move::CloseCode => {
                if let Some(running) = &self.running {
                    running.close_code();
                }
                self.held.code_for = None;
                Ok(())
            }
        }
    }

    /// Start listening: for other devices too, as the wish says (`open`),
    /// or for this machine alone. A failure is kept with the wish it failed
    /// for, so the card says why; and when it was the start for other
    /// devices that failed, this machine's own programs are served all the
    /// same.
    fn start(&mut self, store: &dyn Store, wish: &Wish, open: bool, wake: &Sender<()>) -> Result<(), String> {
        let held = |open: bool, failed: Option<(Wish, String)>| Held { listening: true, open, port: wish.port, name: wish.name.clone(), code_for: None, failed };
        match self.listen(store, wish, open, wake) {
            Ok(running) => {
                self.running = Some(running);
                // For this machine alone, after the wished start failed:
                // why that one failed is still what the card says.
                let failed = if open { None } else { self.held.failed.take() };
                self.held = held(open, failed);
                Ok(())
            }
            Err(why) => {
                let failed = Some((wish.clone(), why.clone()));
                self.held.failed = failed.clone();
                if open && let Ok(running) = self.listen(store, wish, false, wake) {
                    self.running = Some(running);
                    self.held = held(false, failed);
                }
                Err(why)
            }
        }
    }

    /// A listening server over the kept instances and devices: on the
    /// wish's address and port (`open`), or on this machine's own address
    /// and a port the system picks. Its thread keeps `wake`, and tells it
    /// after every action that reached the instances.
    fn listen(&self, store: &dyn Store, wish: &Wish, open: bool, wake: &Sender<()>) -> Result<Listening, String> {
        let identity = identity::kept(store)?;
        let instances = Arc::new(ForClients::new(self.shelf.clone(), wake.clone()).telling_of_quit(self.quit.clone()));
        let devices = Arc::new(KeptDevices::new(self.shelf.clone(), wake.clone()));
        let (listen, port) = if open { (self.listen, wish.port) } else { (IpAddr::V4(Ipv4Addr::LOCALHOST), 0) };
        let setup = Setup { listen, port, name: wish.name.clone(), identity, local: self.local.clone(), web: self.page() };
        let sessions = Arc::new(ForSessions::new(self.shelf.clone(), self.looks.clone()));
        // (`instances.clone()`: one more handle to the same `ForClients`, which
        // is also the server's owner: it reads the start switch, wakes the
        // host when the code changes, and passes on a local program's quit.)
        dry_server::start_with_sessions(setup, instances.clone(), devices, instances, sessions, Arc::new(thinks::ForPages { shelf: self.shelf.clone() }), Arc::new(voice::ForPages::new(self.shelf.clone())), Arc::new(chats::ForPages::new(self.shelf.clone(), self.state.clone())))
    }

    /// Stop the server, if one listens, and wait for its thread to end.
    pub fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop();
        }
        self.held = Held::default();
    }

    /// Where a program on this machine reaches the server, and the pin of
    /// its key: what the host's own file says. `None` while it does not
    /// listen, or lets no local program in.
    pub fn reached(&self) -> Option<(u16, Pin)> {
        let running = self.running.as_ref()?;
        self.local.as_ref().map(|_| (running.port, running.pin))
    }

    /// What the server card shows of it now.
    pub fn shown(&self) -> Shown {
        let failed = self.held.failed.clone();
        let Some(running) = &self.running else { return Shown { failed, ..Shown::default() } };
        let local = Some(running.port);
        // For this machine alone: to the devices, and so on the card, it is off.
        if !self.held.open {
            return Shown { local, failed, ..Shown::default() };
        }
        let address = format!("{}:{}", running.address, running.port);
        // As a program on this machine is told it (`dry pair`): one way of
        // reading an invite out, for the page and for the terminal.
        let now = seconds_now();
        let invite = running.invite(now).map(|invite| {
            // What the code carries is read from the server's door, where
            // the code is: the card says what a phone would really get.
            let (grant, until) = running.carried(now).unwrap_or((None, now));
            let named = running.name.as_deref() == Some(invite.address.as_str());
            let open = dry_core::remote::OpenPairing::of(&invite);
            Invited { code: open.code, link: open.link, check: open.check, address: open.address, grant, until, named }
        });
        Shown { listening: Some(address), local, invite, failed }
    }
}

/// What the server card shows now: the wish, the devices paired, and of
/// the server a host holds (`shown`; `None` where this program holds none)
/// where it listens, its open code, and why it could not start.
pub fn card(shown: Option<Shown>, store: &dyn Store, wish: Wish) -> ServerCard {
    let devices = devices::lines(store);
    let Some(shown) = shown else {
        return ServerCard { wish, devices, ..ServerCard::default() };
    };
    match shown.listening {
        Some(address) => ServerCard { cannot: None, wish, listening: Some(address), problem: None, invite: shown.invite, devices },
        None => {
            let problem = shown.failed.filter(|(failed, _)| *failed == wish).map(|(_, why)| why);
            ServerCard { wish, problem, devices, ..ServerCard::default() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on() -> Wish {
        Wish { on: true, ..Wish::default() }
    }

    /// Listening for other devices too, as `on()` wishes.
    fn listening() -> Held {
        Held { listening: true, open: true, port: on().port, name: on().name, ..Held::default() }
    }

    /// Listening for this machine alone, as while the wish is off.
    fn listening_here() -> Held {
        Held { open: false, ..listening() }
    }

    const START_OPEN: Move = Move::Start { open: true };
    const START_HERE: Move = Move::Start { open: false };

    #[test]
    fn a_wish_for_on_starts_the_server_for_devices_and_off_for_this_machine_alone() {
        assert_eq!(moves(&on(), &Held::default(), 100), [START_OPEN]);
        assert_eq!(moves(&on(), &listening(), 100), []);
        // Off is not "no server": it listens on, for this machine alone.
        assert_eq!(moves(&Wish::default(), &Held::default(), 100), [START_HERE]);
        assert_eq!(moves(&Wish::default(), &listening_here(), 100), []);
        // Switched off or on, it starts again on the other address.
        assert_eq!(moves(&Wish::default(), &listening(), 100), [Move::Stop, START_HERE]);
        assert_eq!(moves(&on(), &listening_here(), 100), [Move::Stop, START_OPEN]);
    }

    #[test]
    fn a_start_that_failed_is_not_tried_again_until_the_wish_changes() {
        let held = Held { failed: Some((on(), "Port 8443 is in use".into())), ..Held::default() };
        assert_eq!(moves(&on(), &held, 100), []);
        let other_port = Wish { port: 9000, ..on() };
        assert_eq!(moves(&other_port, &held, 100), [START_OPEN]);
    }

    #[test]
    fn after_a_start_for_devices_failed_it_listens_for_this_machine_alone_until_the_wish_changes() {
        // What `Serving::start` leaves when the wished port is busy: the
        // failure kept, and a server for this machine alone.
        let fell_back = Held { failed: Some((on(), "Port 8443 is in use".into())), ..listening_here() };
        assert_eq!(moves(&on(), &fell_back, 100), [], "the busy port is not tried at every look");
        // Nor is a code opened: no device reaches it.
        assert_eq!(moves(&Wish { pairing: Some(100), ..on() }, &Held { failed: Some((Wish { pairing: Some(100), ..on() }, "busy".into())), ..listening_here() }, 120), []);
        // Another port wished: tried for the devices again.
        assert_eq!(moves(&Wish { port: 9000, ..on() }, &fell_back, 100), [Move::Stop, START_OPEN]);
        // Switched off: it is already as wished.
        assert_eq!(moves(&Wish::default(), &fell_back, 100), []);
    }

    #[test]
    fn for_this_machine_alone_a_new_wished_port_changes_nothing_and_a_new_name_starts_it_again() {
        // Its port is the system's choice, not the wish's.
        assert_eq!(moves(&Wish { port: 9000, ..Wish::default() }, &listening_here(), 100), []);
        // Its name is what `hello` says.
        assert_eq!(moves(&Wish { name: "Den".into(), ..Wish::default() }, &listening_here(), 100), [Move::Stop, START_HERE]);
    }

    #[test]
    fn pairing_opens_one_code_per_press_and_closes_it() {
        let pairing = Wish { pairing: Some(100), ..on() };
        assert_eq!(moves(&pairing, &listening(), 120), [Move::OpenCode(100)]);
        let opened = Held { code_for: Some(100), ..listening() };
        assert_eq!(moves(&pairing, &opened, 120), [], "a reload does not make a new code");
        assert_eq!(moves(&on(), &opened, 120), [Move::CloseCode]);
        // Left open across a restart, past a code's life: not opened again.
        assert_eq!(moves(&pairing, &listening(), 100 + CODE_LASTS), []);
        // A server started with pairing open gets its code at once.
        assert_eq!(moves(&pairing, &Held::default(), 120), [START_OPEN, Move::OpenCode(100)]);
        // Switched off with a code open: the server that replaces it has none to close.
        assert_eq!(moves(&Wish::default(), &opened, 120), [Move::Stop, START_HERE]);
    }

    #[test]
    fn the_start_switch_changes_nothing_on_a_listening_server() {
        // The server asks the wish itself, at every start.
        assert_eq!(moves(&Wish { may_start: true, ..on() }, &listening(), 100), []);
    }

    #[test]
    fn a_new_port_or_name_while_listening_starts_the_server_again() {
        assert_eq!(moves(&Wish { port: 9000, ..on() }, &listening(), 100), [Move::Stop, START_OPEN]);
        assert_eq!(moves(&Wish { name: "Den".into(), ..on() }, &listening(), 100), [Move::Stop, START_OPEN]);
        // With a code open, the new server opens it again.
        let opened = Held { code_for: Some(100), ..listening() };
        let moved = Wish { port: 9000, pairing: Some(100), ..on() };
        assert_eq!(moves(&moved, &opened, 120), [Move::Stop, START_OPEN, Move::OpenCode(100)]);
    }

    /// No window: the server's parts over a state folder on disk, as a
    /// host starts them, and a client paired with its code.
    #[test]
    fn a_paired_client_sees_an_instance_and_its_words_reach_the_kept_run() {
        use crate::instances::kept::Kept as KeptHere;
        use crate::instances::steered::Steered as _;
        use dry_core::instances::{Action, Begin, Instances as _, Link};
        use std::sync::mpsc::channel;
        use std::time::{Duration, Instant};

        let folder = std::env::temp_dir().join(format!("dry-serve-{}", std::process::id()));
        let shelf: Arc<dyn Shelf> = Arc::new(StateFolder { folder: folder.clone() });
        let store = shelf.open().unwrap();
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        assert_eq!(KeptHere::new(store.as_ref()).start(crate::instances::ENGINE, None, None, &Begin::default()), Ok("helper-1: started".into()));

        let (wake, woken) = channel();
        let identity = dry_server::Identity::make(&[]).unwrap();
        let setup = Setup { listen: IpAddr::V4(Ipv4Addr::LOCALHOST), port: 0, name: "Studio".into(), identity, local: None, web: None };
        let instances = Arc::new(ForClients::new(shelf.clone(), wake.clone()));
        let running = dry_server::start(setup, instances.clone(), Arc::new(KeptDevices::new(shelf.clone(), wake)), instances).unwrap();

        let invite = running.open_code(seconds_now()).unwrap();
        let paired = dry_client::pair(&invite, "phone").unwrap();
        assert_eq!(devices::read(store.as_ref()).map(|devices| devices.len()), Ok(1), "the device is kept in the store");
        let remote = dry_client::Remote::start(paired).unwrap();
        // (A test waits a while for the client's own thread; the app never does.)
        let within = |what: &str, done: &dyn Fn() -> bool| {
            let started = Instant::now();
            while !done() {
                assert!(started.elapsed() < Duration::from_secs(10), "waited 10 s for: {what}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        within("the instance is mirrored", &|| matches!(remote.status().link, Link::Live { .. }) && remote.list().len() == 1);
        assert_eq!(remote.list()[0].id, "helper-1");

        let said = remote.act(Action::Say { id: "helper-1".into(), words: "Hi from the phone".into() });
        assert_eq!(said, Ok("Sent.".into()));
        let kept_last = || crate::instances::read(store.as_ref(), "helper-1").map(|seen| seen.shown().instance.last).unwrap_or_default();
        within("the words are in the kept run", &|| kept_last() == "Hi from the phone");
        within("the window was woken", &|| woken.try_recv().is_ok());

        remote.stop();
        running.stop();
        let _ = std::fs::remove_dir_all(&folder);
    }
}
