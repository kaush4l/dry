//! A remote control against a real server, started in this test process
//! on `127.0.0.1` with a port the system picks. The server's app is
//! scripted (`FarApp`): one session, `shell-3`, with a real screen the test
//! writes to as a program would, and a list of all that was asked of it.
//!
//! ```text
//!   the test, as a pump ── Ask ──► RemoteMachine ── TLS, pinned, a paired device's token ──► dry-server ──► FarApp
//!        │                                                                                               │
//!        └─ what each Take gives is written to a screen here ◄──────── the stream ◄──────── what the test "wrote"
//! ```
//!
//! What must hold: the screen here ends as the server's; keys arrive in
//! order, once; an end and a `bye` end it here, each with what the server
//! said; a lost connection is tried again and the screen is whole again,
//! with nothing typed before sent after; and the token is in a header,
//! never in an address (`Recording`, at the end, is a server that writes
//! down every request it gets).

use dry_client::{FarSessions, KEY_DIFFERS, Linked, ONLY_A_TERMINAL, Over, RemoteMachine, SavedPairing, TERMINAL, pair};
use dry_core::instances::fixture::Still;
use dry_core::machine::{Answer, Ask, Ended, Machine, Mode};
use dry_core::remote::{Code, KEPT_LINES, May, Painted, Problem, ScreenText, SessionCard, SessionState, Until};
use dry_core::terminal::Screen;
use dry_server::{Devices, Fixed, Followed, Identity, Listening, MemoryDevices, Sessions, Setup, Waiting, start_with_sessions};
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The one session the far app has.
const ID: &str = "shell-3";

/// The scripted app behind the server.
struct FarApp {
    state: Mutex<Far>,
}

struct Far {
    may: May,
    /// The session's screen; `None`: its terminal is gone.
    screen: Option<Screen>,
    /// Every byte its program "wrote".
    fed: Vec<u8>,
    ended: Option<Ended>,
    /// Every byte typed into it, in the order it arrived.
    typed: Vec<u8>,
    /// Everything else asked, in order: `size 100x30`, `stop`, `open shell`, …
    asked: Vec<String>,
    /// How many times a screen was painted for a stream.
    painted: usize,
    /// What `watch` was given: called when something was written.
    hook: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl FarApp {
    /// One running session, 40 by 6, with seeing and typing switched on.
    fn new() -> Arc<FarApp> {
        let may = May { see_sessions: true, type_into_sessions: true, open_sessions: false };
        let far = Far { may, screen: Some(Screen::new(40, 6)), fed: Vec::new(), ended: None, typed: Vec::new(), asked: Vec::new(), painted: 0, hook: None };
        Arc::new(FarApp { state: Mutex::new(far) })
    }

    /// Change something, and tell the server's streams.
    fn change(&self, change: impl FnOnce(&mut Far)) {
        let hook = {
            let mut far = self.state.lock().unwrap();
            change(&mut far);
            far.hook.clone()
        };
        if let Some(hook) = hook {
            hook();
        }
    }

    /// The program wrote these bytes.
    fn writes(&self, bytes: &[u8]) {
        self.change(|far| {
            far.fed.extend_from_slice(bytes);
            if let Some(screen) = &mut far.screen {
                screen.write(bytes);
            }
        });
    }

    /// What the far screen shows, where its cursor is, and its title.
    fn shows(&self) -> (String, String, String) {
        let far = self.state.lock().unwrap();
        let screen = far.screen.as_ref().expect("a screen");
        (screen.text(), format!("{:?}", screen.cursor()), screen.title().to_string())
    }

    fn typed(&self) -> Vec<u8> {
        self.state.lock().unwrap().typed.clone()
    }

    fn asked(&self) -> Vec<String> {
        self.state.lock().unwrap().asked.clone()
    }

    /// How many times a screen was painted for a stream: once for each
    /// stream opened, and once more for each change of size.
    fn streams(&self) -> usize {
        self.state.lock().unwrap().painted
    }

    fn known(&self, id: &str) -> Result<(), Problem> {
        if id == ID { Ok(()) } else { Err(Problem::new(Code::NotFound, format!("{id}: no session by that id"))) }
    }
}

/// A wait is never asked for here.
struct Never;

impl Waiting for Never {
    fn look(&mut self) -> Option<Result<dry_core::remote::Waited, Problem>> {
        None
    }
}

/// The far app as the server holds it. (A handle of its own: the server
/// takes what it is given for itself, and the test keeps looking inside.)
struct Behind(Arc<FarApp>);

impl std::ops::Deref for Behind {
    type Target = FarApp;

    fn deref(&self) -> &FarApp {
        &self.0
    }
}

impl Sessions for Behind {
    fn may(&self) -> May {
        self.state.lock().unwrap().may
    }

    fn kinds(&self) -> Vec<String> {
        vec!["shell".to_string(), "claude".to_string()]
    }

    fn list(&self, _whole_paths: bool) -> Vec<SessionCard> {
        let far = self.state.lock().unwrap();
        let (columns, lines) = far.screen.as_ref().map_or((0, 0), |screen| (screen.columns(), screen.lines()));
        let state = far.ended.map_or(SessionState::Running, SessionState::Ended);
        vec![SessionCard { id: ID.into(), kind: "shell".into(), mode: Mode::Native, state, folder: "notes".into(), title: String::new(), columns, lines, version: far.fed.len() as u64 }]
    }

    fn screen(&self, id: &str) -> Result<ScreenText, Problem> {
        self.known(id)?;
        let far = self.state.lock().unwrap();
        let screen = far.screen.as_ref().ok_or_else(|| Problem::new(Code::NotNow, format!("{id}: its terminal is not open, so there is no screen")))?;
        Ok(ScreenText { id: id.into(), columns: screen.columns(), lines: screen.lines(), text: screen.text(), ended: far.ended.is_some(), seq: far.fed.len() as u64 })
    }

    fn painted(&self, id: &str) -> Result<Painted, Problem> {
        self.known(id)?;
        let mut far = self.state.lock().unwrap();
        far.painted += 1;
        let screen = far.screen.as_ref().ok_or_else(|| Problem::new(Code::NotNow, format!("{id}: its terminal is not open, so there is no screen")))?;
        Ok(Painted { columns: screen.columns(), lines: screen.lines(), seq: far.fed.len() as u64, repaint: screen.repaint(KEPT_LINES) })
    }

    fn follow(&self, id: &str, seen: u64, most: usize) -> Option<Followed> {
        let far = self.state.lock().unwrap();
        let screen = far.screen.as_ref().filter(|_| id == ID)?;
        let fed = far.fed.len() as u64;
        let (columns, lines, ended) = (screen.columns(), screen.lines(), far.ended.is_some());
        if seen > fed {
            return Some(Followed { bytes: Vec::new(), at: fed, lost: true, fed, columns, lines, ended });
        }
        let from = seen as usize;
        let bytes = far.fed[from..(from + most).min(far.fed.len())].to_vec();
        Some(Followed { at: seen + bytes.len() as u64, bytes, lost: false, fed, columns, lines, ended })
    }

    fn open(&self, kind: &str) -> Result<String, Problem> {
        self.state.lock().unwrap().asked.push(format!("open {kind}"));
        Ok("shell-4".to_string())
    }

    fn keys(&self, id: &str, bytes: &[u8]) -> Result<(), Problem> {
        self.known(id)?;
        self.state.lock().unwrap().typed.extend_from_slice(bytes);
        Ok(())
    }

    fn size(&self, id: &str, columns: u16, lines: u16) -> Result<(), Problem> {
        self.known(id)?;
        self.change(|far| {
            far.asked.push(format!("size {columns}x{lines}"));
            if let Some(screen) = &mut far.screen {
                screen.resize(usize::from(columns), usize::from(lines));
            }
        });
        Ok(())
    }

    fn stop(&self, id: &str) -> Result<String, Problem> {
        self.known(id)?;
        self.state.lock().unwrap().asked.push("stop".to_string());
        Ok(format!("{id}: stopped"))
    }

    fn open_again(&self, id: &str) -> Result<String, Problem> {
        self.known(id)?;
        Ok(format!("{id}: opened again"))
    }

    fn remove(&self, id: &str) -> Result<String, Problem> {
        self.known(id)?;
        self.state.lock().unwrap().asked.push("remove".to_string());
        Ok(format!("{id}: removed"))
    }

    fn call(&self, tool: &str, _arguments: Value) -> Result<String, String> {
        Err(format!("{tool}: the far app has no tools"))
    }

    fn look(&self, then: Box<dyn FnOnce() + Send>) {
        then();
    }

    fn wait(&self, _id: &str, _until: Until) -> Result<Box<dyn Waiting>, Problem> {
        Ok(Box::new(Never))
    }

    fn watch(&self, fed: Arc<dyn Fn() + Send + Sync>) {
        self.state.lock().unwrap().hook = Some(fed);
    }
}

/// A server and what it was started with, so a test can look inside it,
/// or start it again the same way.
struct Served {
    running: Listening,
    identity: Identity,
    app: Arc<FarApp>,
    devices: Arc<MemoryDevices>,
}

fn served() -> Served {
    let identity = Identity::make(&[]).unwrap();
    let (app, devices) = (FarApp::new(), Arc::new(MemoryDevices::new()));
    let running = serve(0, &identity, &app, &devices);
    Served { running, identity, app, devices }
}

/// Start a server on this port with these parts.
fn serve(port: u16, identity: &Identity, app: &Arc<FarApp>, devices: &Arc<MemoryDevices>) -> Listening {
    let setup = Setup { listen: IpAddr::V4(Ipv4Addr::LOCALHOST), port, name: "Studio Mac".into(), identity: identity.clone(), local: None, web: None };
    start_with_sessions(setup, Arc::new(Still::new(vec![])), devices.clone(), Arc::new(Fixed { may_start: false }), Arc::new(Behind(app.clone())), Arc::new(dry_server::NoThinks), Arc::new(dry_server::NoVoices), Arc::new(dry_server::NoChats)).unwrap()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// Pair with the server by its invite, as a computer.
fn paired(served: &Served) -> SavedPairing {
    pair(&served.running.open_code(now()).unwrap(), "dry on a computer").unwrap()
}

/// Wait until `done` is true, looking every 10 ms, for at most 15 s.
fn within(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(15), "waited 15 s for: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// The screen here, driven as a pump drives one: each `Take` written to it.
struct Here {
    machine: RemoteMachine,
    screen: Arc<Mutex<Screen>>,
    /// Every size the machine said a screen is painted at.
    sizes: Arc<Mutex<Vec<(usize, usize)>>>,
    ended: Option<Ended>,
    /// The sentence the machine refused a `Take` with, once it left.
    left: Option<String>,
}

impl Here {
    /// A machine for `ID` on the server `saved` names, opened at 40 by 6.
    fn attach(saved: &SavedPairing) -> Here {
        let screen = Arc::new(Mutex::new(Screen::new(40, 6)));
        let sizes = Arc::new(Mutex::new(Vec::new()));
        let (fits, told) = (screen.clone(), sizes.clone());
        let mut machine = RemoteMachine::new(saved, ID).unwrap().telling_size(move |columns, lines| {
            told.lock().unwrap().push((columns, lines));
            fits.lock().unwrap().resize(columns, lines);
        });
        assert_eq!(machine.answer(Ask::Open { command: vec![], columns: 40, lines: 6, folder: None }), Answer::Opened { terminal: TERMINAL });
        Here { machine, screen, sizes, ended: None, left: None }
    }

    /// One take, written to the screen here.
    fn take(&mut self) {
        match self.machine.answer(Ask::Take { terminal: TERMINAL }) {
            Answer::Took { bytes, ended, .. } => {
                self.screen.lock().unwrap().write(&bytes);
                self.ended = self.ended.or(ended);
            }
            Answer::Refused { why } => self.left = Some(why),
            other => panic!("a take was answered {other:?}"),
        }
    }

    /// Take again and again until `done` says so.
    fn until(&mut self, what: &str, mut done: impl FnMut(&Here) -> bool) {
        let started = Instant::now();
        loop {
            self.take();
            if done(self) {
                return;
            }
            assert!(started.elapsed() < Duration::from_secs(15), "waited 15 s for: {what}; here: {:?}, standing: {:?}", self.shows(), self.machine.link().standing());
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the screen here shows, where its cursor is, and its title.
    fn shows(&self) -> (String, String, String) {
        let screen = self.screen.lock().unwrap();
        (screen.text(), format!("{:?}", screen.cursor()), screen.title().to_string())
    }

    fn type_in(&mut self, text: &str) -> Answer {
        self.machine.answer(Ask::Type { terminal: TERMINAL, bytes: text.as_bytes().to_vec() })
    }

    fn live(&self) -> bool {
        self.machine.link().standing().link == Linked::Live
    }
}

#[test]
fn what_the_far_program_wrote_before_and_after_attaching_ends_on_the_screen_here_as_on_the_servers() {
    let served = served();
    // Before anybody watched: colours, a title, more lines than the screen is high.
    served.app.writes(b"\x1b]0;notes\x07$ ls\r\n\x1b[1;34mdocs\x1b[0m  notes.txt\r\n");
    for line in 1..=9 {
        served.app.writes(format!("line {line}\r\n").as_bytes());
    }
    served.app.writes(b"$ ");
    let mut here = Here::attach(&paired(&served));
    here.until("the screen here is the server's", |here| here.shows() == served.app.shows());
    assert!(here.shows().0.ends_with("line 9\n$"), "{:?}", here.shows());
    assert_eq!(here.shows().2, "notes");
    assert_eq!(*here.sizes.lock().unwrap(), [(40, 6)], "the first thing taken was the screen, painted whole");

    // After: what the program writes arrives as it writes.
    served.app.writes(b"echo hi\r\nhi\r\n$ ");
    here.until("what was written since is here too", |here| here.shows() == served.app.shows());
    served.app.writes("caf\u{e9} \u{2713}\r\n".as_bytes());
    here.until("letters of several bytes too", |here| here.shows() == served.app.shows());
    assert_eq!(served.app.streams(), 1, "one stream, painted once: the rest came as bytes");
    // Watching typed nothing and asked for nothing.
    assert!(served.app.typed().is_empty() && served.app.asked().is_empty());
    drop(here);
    served.running.stop();
}

#[test]
fn keys_arrive_in_order_and_a_paste_larger_than_one_request_arrives_whole() {
    let served = served();
    let mut here = Here::attach(&paired(&served));
    here.until("the stream is open", |here| here.live());
    for part in ["ec", "ho", " hi", "\r"] {
        assert_eq!(here.type_in(part), Answer::Typed);
    }
    within("the keys reached the far program", || served.app.typed() == b"echo hi\r");
    // 100 KB at once: more than one request takes (48 KB), sent in parts, in order.
    let paste: String = (0..100 * 1024).map(|at| char::from(b'a' + (at % 26) as u8)).collect();
    assert_eq!(here.type_in(&paste), Answer::Typed);
    assert_eq!(here.type_in("\r"), Answer::Typed);
    let mut whole = b"echo hi\r".to_vec();
    whole.extend_from_slice(paste.as_bytes());
    whole.push(b'\r');
    within("the paste arrived whole", || served.app.typed().len() == whole.len());
    assert!(served.app.typed() == whole, "in the order it was typed");
    let standing = here.machine.link().standing();
    assert_eq!((standing.typed, standing.settled, standing.not_sent, standing.refused), (whole.len() as u64, whole.len() as u64, 0, None));
    drop(here);
    served.running.stop();
}

#[test]
fn a_resize_reaches_the_far_terminal_and_the_screen_here_is_painted_at_the_new_size() {
    let served = served();
    served.app.writes(b"0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJ");
    let mut here = Here::attach(&paired(&served));
    here.until("the screen here is the server's", |here| here.shows() == served.app.shows());
    assert_eq!(here.machine.answer(Ask::Resize { terminal: TERMINAL, columns: 20, lines: 8 }), Answer::Resized);
    within("the far screen took the size", || served.app.asked() == ["size 20x8"]);
    here.until("the screen here was painted again, at that size", |here| here.sizes.lock().unwrap().last() == Some(&(20, 8)) && here.shows() == served.app.shows());
    let screen = here.screen.lock().unwrap();
    assert_eq!((screen.columns(), screen.lines()), (20, 8));
    drop(screen);
    // The size the far screen has now is not asked for again.
    assert_eq!(here.machine.answer(Ask::Resize { terminal: TERMINAL, columns: 20, lines: 8 }), Answer::Resized);
    thread::sleep(Duration::from_millis(200));
    assert_eq!(served.app.asked(), ["size 20x8"]);
    drop(here);
    served.running.stop();
}

#[test]
fn the_far_programs_end_is_the_end_here_with_its_code() {
    let served = served();
    let mut here = Here::attach(&paired(&served));
    here.until("the stream is open", |here| here.live());
    served.app.writes(b"bye\r\n");
    served.app.change(|far| far.ended = Some(Ended::Code(7)));
    here.until("the end arrived", |here| here.ended.is_some());
    assert_eq!(here.ended, Some(Ended::Code(7)));
    assert_eq!(here.shows().0, "bye", "its last words came before its end");
    assert_eq!(here.machine.link().standing().over, Some(Over::Ended(Ended::Code(7))));
    // Typed after the end: refused here, and never sent.
    assert!(matches!(here.type_in("x"), Answer::Refused { why } if why.contains("its program has ended")));
    thread::sleep(Duration::from_millis(200));
    assert!(served.app.typed().is_empty());
    drop(here);
    served.running.stop();
}

#[test]
fn a_bye_ends_it_here_with_the_servers_sentence_and_it_is_not_tried_again() {
    let served = served();
    served.app.writes(b"$ ");
    let mut here = Here::attach(&paired(&served));
    here.until("the stream is open", |here| here.live() && here.shows() == served.app.shows());
    // The person at the server switches seeing off, and its host looks.
    served.app.change(|far| far.may.see_sessions = false);
    served.running.looked();
    here.until("the session left", |here| here.left.is_some());
    let sentence = "Seeing the server's sessions from another device is switched off on the server.";
    assert_eq!(here.left.as_deref(), Some(sentence));
    assert_eq!(here.machine.link().standing().over, Some(Over::Left(Problem::new(Code::SeeingOff, sentence))));
    // Switched on again: nothing here asks for the stream by itself.
    let painted = served.app.streams();
    served.app.change(|far| far.may.see_sessions = true);
    thread::sleep(Duration::from_millis(2500));
    assert_eq!(served.app.streams(), painted, "a switch that went off is not asked again until the person asks");
    assert!(matches!(here.type_in("x"), Answer::Refused { .. }));
    assert!(served.app.typed().is_empty());
    drop(here);

    // Asked again by the person (a new machine): it attaches. Then this
    // device is removed on the server: that ends it too, with why.
    let saved = paired(&served);
    let mut again = Here::attach(&saved);
    again.until("it attached again", |here| here.live() && here.shows() == served.app.shows());
    for device in served.devices.list() {
        served.devices.forget(&device.id).unwrap();
    }
    served.running.looked();
    again.until("the session left", |here| here.left.is_some());
    assert_eq!(again.left.as_deref(), Some("This device was removed on the server."));
    assert!(matches!(again.machine.link().standing().over, Some(Over::Left(problem)) if problem.code == Code::NotPaired));
    drop(again);
    served.running.stop();
}

#[test]
fn a_session_the_device_may_not_see_or_that_is_not_there_is_refused_at_once_and_not_tried_again() {
    let served = served();
    let saved = paired(&served);
    served.app.change(|far| far.may.see_sessions = false);
    let mut unseen = Here::attach(&saved);
    unseen.until("it was refused", |here| here.left.is_some());
    assert_eq!(unseen.left.as_deref(), Some("Seeing the server's sessions from another device is switched off on the server."));
    served.app.change(|far| far.may.see_sessions = true);
    // A session there is not.
    let mut nowhere = RemoteMachine::new(&saved, "shell-9").unwrap();
    assert_eq!(nowhere.answer(Ask::Open { command: vec![], columns: 80, lines: 24, folder: None }), Answer::Opened { terminal: TERMINAL });
    within("it was refused", || nowhere.link().standing().over.is_some());
    assert_eq!(nowhere.answer(Ask::Take { terminal: TERMINAL }), Answer::Refused { why: "shell-9: no session by that id".into() });
    thread::sleep(Duration::from_millis(1500));
    assert_eq!(served.app.streams(), 0, "no stream was ever opened, and none was tried again");
    served.running.stop();
}

#[test]
fn a_dropped_connection_is_retried_and_the_screen_is_whole_again_and_nothing_typed_before_is_sent_after() {
    let served = served();
    let port = served.running.port;
    served.app.writes(b"$ make\r\ncompiling...\r\n");
    let mut here = Here::attach(&paired(&served));
    here.until("the screen here is the server's", |here| here.live() && here.shows() == served.app.shows());

    // The server goes away; its program runs on and writes meanwhile.
    served.running.stop();
    here.until("the connection is lost, and said", |here| matches!(here.machine.link().standing().link, Linked::Lost { .. }));
    served.app.writes(b"done.\r\n$ ");
    // Typed while it is lost: refused, counted, and kept nowhere.
    let said = match here.type_in("rm -rf build\r") {
        Answer::Refused { why } => why,
        other => panic!("typed into a lost connection: {other:?}"),
    };
    assert_eq!(said, "Not sent: the connection to Studio Mac is lost. It is not sent later: type it again once the screen is back.");
    let standing = here.machine.link().standing();
    assert_eq!(standing.not_sent, 13);
    assert!(matches!(&standing.link, Linked::Lost { why } if why.starts_with("Nothing answers at 127.0.0.1:") || why == "The server ended the connection." || why.contains("could not be reached")), "{standing:?}");

    // It is back, at the same address, with the same key: found again by itself.
    let again = serve(port, &served.identity, &served.app, &served.devices);
    here.until("the stream is open again, and the screen whole", |here| here.live() && here.shows() == served.app.shows());
    assert!(here.shows().0.ends_with("done.\n$"), "{:?}", here.shows());
    // What was typed while it was lost is not sent now.
    thread::sleep(Duration::from_millis(400));
    assert!(served.app.typed().is_empty(), "old keys were replayed: {:?}", String::from_utf8_lossy(&served.app.typed()));
    assert_eq!(here.machine.link().standing().not_sent, 13, "and the person is still told");
    // What is typed from now on is, and then nothing is owed any more.
    assert_eq!(here.type_in("ls\r"), Answer::Typed);
    within("the new keys arrived", || served.app.typed() == b"ls\r");
    within("typing works again", || here.machine.link().standing().not_sent == 0);
    drop(here);
    again.stop();
}

#[test]
fn files_and_commands_are_refused_and_nothing_of_them_reaches_the_server() {
    let served = served();
    let mut here = Here::attach(&paired(&served));
    here.until("the stream is open", |here| here.live());
    for ask in [Ask::Run { command: "cat /etc/passwd".into() }, Ask::Read { path: "notes.txt".into() }, Ask::Write { path: "x".into(), text: "y".into() }, Ask::List { path: String::new() }, Ask::Find { path: "x".into() }] {
        assert_eq!(here.machine.answer(ask), Answer::Refused { why: ONLY_A_TERMINAL.into() });
    }
    // Leaving does not stop the far program either.
    assert_eq!(here.machine.answer(Ask::Close { terminal: TERMINAL }), Answer::Closed);
    thread::sleep(Duration::from_millis(200));
    assert!(served.app.typed().is_empty() && served.app.asked().is_empty(), "{:?}", served.app.asked());
    served.running.stop();
}

#[test]
fn a_wrong_pin_connects_nothing_and_sends_nothing() {
    let served = served();
    let other = Identity::make(&[]).unwrap().pin().unwrap();
    let wrong = SavedPairing { pin: other.to_link(), ..paired(&served) };
    let mut here = Here::attach(&wrong);
    here.until("the key was refused", |here| matches!(here.machine.link().standing().link, Linked::Lost { .. }));
    assert_eq!(here.machine.link().standing().link, Linked::Lost { why: KEY_DIFFERS.to_string() });
    // Nothing is typed into a server that is not the one paired with.
    assert!(matches!(here.type_in("secret\r"), Answer::Refused { .. }));
    here.take();
    thread::sleep(Duration::from_millis(300));
    assert_eq!((served.app.streams(), served.app.typed(), served.app.asked()), (0, Vec::new(), Vec::new()));
    assert_eq!(here.shows().0, "", "and nothing of it was shown");
    // The same for what is asked of its sessions.
    let far = FarSessions::of(&wrong).unwrap();
    assert_eq!(far.list().unwrap_err().error, KEY_DIFFERS);
    assert_eq!(far.stop(ID).unwrap_err().error, KEY_DIFFERS);
    assert!(served.app.asked().is_empty());
    drop(here);
    served.running.stop();
}

#[test]
fn a_servers_sessions_are_listed_opened_stopped_and_removed_and_each_switch_is_said() {
    let served = served();
    let far = FarSessions::of(&paired(&served)).unwrap();
    assert_eq!(far.may(), Ok(May { see_sessions: true, type_into_sessions: true, open_sessions: false }));
    let listed = far.list().unwrap();
    assert_eq!(listed.kinds, ["shell", "claude"]);
    assert_eq!(listed.sessions.iter().map(|card| (card.id.as_str(), card.folder.as_str())).collect::<Vec<_>>(), [(ID, "notes")]);
    assert_eq!(far.state(ID), Ok(SessionState::Running));
    assert_eq!(far.state("shell-9").unwrap_err().code, Code::NotFound);
    assert_eq!(far.stop(ID), Ok(format!("{ID}: stopped")));
    assert_eq!(far.remove(ID), Ok(format!("{ID}: removed")));
    // Each switch that is off is the server's own refusal, by its code.
    assert_eq!(far.open("shell").unwrap_err().code, Code::OpeningOff);
    served.app.change(|far| far.may = May { see_sessions: false, type_into_sessions: false, open_sessions: true });
    assert_eq!(far.open("shell").map(|opened| opened.id), Ok("shell-4".to_string()));
    assert_eq!(far.list().unwrap_err().code, Code::SeeingOff);
    assert_eq!(far.stop(ID).unwrap_err().code, Code::TypingOff);
    assert_eq!(far.remove(ID).unwrap_err().code, Code::TypingOff);
    assert_eq!(far.may(), Ok(May { see_sessions: false, type_into_sessions: false, open_sessions: true }));
    assert_eq!(served.app.asked(), ["stop", "remove", "open shell"]);
    // A device the server removed is told so.
    for device in served.devices.list() {
        served.devices.forget(&device.id).unwrap();
    }
    assert_eq!(far.list().unwrap_err().code, Code::NotPaired);
    assert_eq!(far.may().unwrap_err().code, Code::NotPaired);
    served.running.stop();
}

/// A server that takes any request, writes down its first lines, and
/// answers what a real one would: so a test reads exactly what was sent.
mod recording {
    use super::*;
    use dry_core::remote::Output;
    use rustls::{ServerConnection, StreamOwned};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    pub struct Recording {
        pub port: u16,
        pub identity: Identity,
        /// Every request's head: its first line and its headers.
        pub heads: Arc<Mutex<Vec<String>>>,
        /// Every request's body.
        pub bodies: Arc<Mutex<Vec<String>>>,
    }

    /// Start one on a free port. Its threads end with the test process.
    pub fn start() -> Recording {
        let identity = Identity::make(&[]).unwrap();
        let tls = Arc::new(identity.tls().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (heads, bodies) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let (kept_heads, kept_bodies) = (heads.clone(), bodies.clone());
        thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                let (tls, heads, bodies) = (tls.clone(), kept_heads.clone(), kept_bodies.clone());
                thread::spawn(move || {
                    let Ok(connection) = ServerConnection::new(tls) else { return };
                    let mut stream = StreamOwned::new(connection, socket);
                    // One connection may carry several requests, one after another.
                    while let Some((head, body)) = request(&mut stream) {
                        heads.lock().unwrap().push(head.clone());
                        bodies.lock().unwrap().push(body);
                        if !answer(&mut stream, &head) {
                            return;
                        }
                    }
                });
            }
        });
        Recording { port, identity, heads, bodies }
    }

    /// Read one request: its head, and its body by the length the head says.
    fn request(stream: &mut impl Read) -> Option<(String, String)> {
        let mut bytes = Vec::new();
        let mut one = [0u8; 1];
        while !bytes.ends_with(b"\r\n\r\n") {
            if stream.read(&mut one).ok()? == 0 {
                return None;
            }
            bytes.push(one[0]);
        }
        let head = String::from_utf8_lossy(&bytes).to_string();
        let length = head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|length| length.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).ok()?;
        Some((head, String::from_utf8_lossy(&body).to_string()))
    }

    /// Answer one request. `false`: the connection is done with.
    fn answer(stream: &mut impl Write, head: &str) -> bool {
        let first = head.lines().next().unwrap_or_default();
        let json = |body: &str| format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}", body.len());
        // A stream: its first event, and then it stays open, silent.
        let events = |frame: String| format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\r\n{:x}\r\n{frame}\r\n", frame.len());
        let (text, stays_open) = if first.starts_with("GET /v1/sessions/shell-3/output") {
            (events(Output::Screen(Painted { columns: 40, lines: 6, seq: 0, repaint: b"\x1bcrecorded".to_vec() }).frame()), true)
        } else if first.starts_with("GET /v1/events") {
            let hello = r#"{"protocol":1,"name":"Recorder","may_start":false,"instances":[],"sessions":[],"may":{"see_sessions":true,"type_into_sessions":true,"open_sessions":true}}"#;
            (events(format!("event: hello\ndata: {hello}\n\n")), true)
        } else if first.starts_with("GET /v1/sessions") {
            (json(r#"{"sessions":[],"kinds":["shell"]}"#), false)
        } else if first.starts_with("POST /v1/sessions ") {
            (json(r#"{"done":"shell-4: opened","id":"shell-4"}"#), false)
        } else {
            (json(r#"{"done":"Done."}"#), false)
        };
        if stream.write_all(text.as_bytes()).is_err() || stream.flush().is_err() {
            return false;
        }
        if stays_open {
            // Silent until the test process ends; the client leaves first.
            thread::sleep(Duration::from_secs(600));
            return false;
        }
        true
    }
}

/// Every request a remote control and `FarSessions` make, as a server
/// receives it: the token is in the `authorization` header of each, and in
/// no address, no body, and nothing either of them prints or says.
#[test]
fn the_token_travels_in_the_authorization_header_only_never_in_an_address_a_body_or_a_sentence() {
    let recording = recording::start();
    let token = "f00dfacef00dfacef00dfacef00dfacef00dfacef00dfacef00dfacef00dface1";
    let saved = SavedPairing { address: "127.0.0.1".into(), port: recording.port, pin: recording.identity.pin().unwrap().to_link(), token: token.into(), name: "Recorder".into() };
    let mut here = Here::attach(&saved);
    here.until("the recorded screen is here", |here| here.shows().0 == "recorded");
    assert_eq!(here.type_in("ls\r"), Answer::Typed);
    assert_eq!(here.machine.answer(Ask::Resize { terminal: TERMINAL, columns: 100, lines: 30 }), Answer::Resized);
    let far = FarSessions::of(&saved).unwrap();
    far.list().unwrap();
    far.may().unwrap();
    far.open("shell").unwrap();
    far.stop(ID).unwrap();
    far.remove(ID).unwrap();
    let firsts = || recording.heads.lock().unwrap().iter().map(|head| head.lines().next().unwrap_or_default().to_string()).collect::<Vec<_>>();
    within("every request was recorded", || firsts().len() == 8);
    let mut asked = firsts();
    asked.sort();
    let expected = [
        "GET /v1/events HTTP/1.1",
        "GET /v1/sessions HTTP/1.1",
        "GET /v1/sessions/shell-3/output HTTP/1.1",
        "POST /v1/sessions HTTP/1.1",
        "POST /v1/sessions/shell-3/keys HTTP/1.1",
        "POST /v1/sessions/shell-3/remove HTTP/1.1",
        "POST /v1/sessions/shell-3/size HTTP/1.1",
        "POST /v1/sessions/shell-3/stop HTTP/1.1",
    ];
    assert_eq!(asked, expected);
    for head in recording.heads.lock().unwrap().iter() {
        let first = head.lines().next().unwrap();
        assert!(!first.contains(token), "the token is in an address: {first}");
        let carrying: Vec<&str> = head.lines().filter(|line| line.contains(token)).collect();
        assert_eq!(carrying.len(), 1, "{head}");
        assert_eq!(carrying[0].to_ascii_lowercase(), format!("authorization: bearer {token}"), "{head}");
    }
    for body in recording.bodies.lock().unwrap().iter() {
        assert!(!body.contains(token), "the token is in a body: {body}");
    }
    // Nor in anything they print or say.
    let said = format!("{:?} {far:?} {:?} {saved:?}", here.machine, here.machine.link().standing());
    assert!(!said.contains(token), "{said}");
    drop(here);
}
