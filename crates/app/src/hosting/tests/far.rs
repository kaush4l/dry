//! The connect mode, end to end in this test process: two hosts, each on
//! a state folder of its own. One is the server, with real shells; the
//! other is paired with it by the link its pairing shows, and attaches to
//! its sessions as a remote control.
//!
//! ```text
//!   there: Scratch ─ Host (the server, on 127.0.0.1) ─ shell-22101, a real shell in a pty
//!                      ▲ TLS, pinned; the token its pairing gave
//!   here:  Scratch ─ Host ─ shell-22151 (mode: connect) ─ a RemoteMachine and a pump ─ the screen `shell-22151`
//!
//!   a tool here (attach_session, start_session in the connect mode, stop_session, remove_session, far_sessions)
//!   host.type_into, host.read, host.wait, read_session: the same as for a session of this machine
//! ```
//!
//! The screens are the whole program's, by id, so the two hosts' sessions
//! get numbers apart (`from` for the server's, 50 more for the client's),
//! and no other test's: 22100 and up are this file's.

use dry_core::ui::LANGUAGES;
use std::time::{Duration, Instant};

use dry_core::instances::Who;
use dry_core::machine::{Ended, Mode};
use dry_core::remote::{Code, Until, Waited};
use serde_json::json;

use super::{Scratch, nobody, screen, until};
use crate::hosting::Host;
use crate::sessions::{self, State, far, shown};
use crate::store::Store;
use crate::{network, terminals, tools};

const SEEING_OFF: &str = "the server has seeing sessions switched off: on the server, allow it on its server page or with `dry call allow_seeing_sessions '{\"answer\":\"yes\"}'`";
const TYPING_OFF: &str = "the server has typing into sessions switched off: on the server, allow it on its server page or with `dry call allow_typing '{\"answer\":\"yes\"}'`";
const OPENING_OFF: &str = "the server has opening sessions switched off: on the server, allow it on its server page or with `dry call allow_opening_sessions '{\"answer\":\"yes\"}'`";

/// A server and a client paired with it, both in this process.
struct Two {
    there: Scratch,
    here: Scratch,
    /// The server's host, and the client's: `None` while a test has
    /// stopped one, as an app that was closed.
    server: Option<Host>,
    client: Option<Host>,
}

/// What a paired device may do on the server: see, type, open.
#[derive(Clone, Copy)]
struct May(bool, bool, bool);

const ALL: May = May(true, true, true);

impl Two {
    /// A server on this machine only, with its switches as given, and a
    /// client that paired with it by the link its pairing shows. `from`:
    /// the number before the server's first session; the client's start
    /// 50 later.
    fn paired(test: &str, from: u32, may: May) -> Two {
        let there = Scratch::new(&format!("far-{test}-there"), from);
        let server = there.host(nobody());
        // A port of its own, kept: the server is found there again after it stopped.
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let wish = network::Wish { on: true, port, name: "Studio Mac".into(), pairing: Some(tools::seconds_now()), ..network::wish(&there.store()).unwrap() };
        network::keep_wish(&there.store(), &wish).unwrap();
        let here = Scratch::new(&format!("far-{test}-here"), from + 50);
        let client = here.host(nobody());
        let two = Two { there, here, server: Some(server), client: Some(client) };
        two.allow(may);
        let link = two.server().server().invite.expect("a pairing code is open").link;
        // The client pairs as a person does: with the link, through the tool.
        let said = two.call("connect_by_link", json!({ "link": link })).unwrap();
        assert!(said.starts_with("paired with Studio Mac at 127.0.0.1:"), "{said}");
        two
    }

    fn server(&self) -> &Host {
        self.server.as_ref().expect("the server's app runs")
    }

    fn client(&self) -> &Host {
        self.client.as_ref().expect("the app here runs")
    }

    /// Set the server's three switches, as its person does, and have it look.
    fn allow(&self, May(see, type_into, open): May) {
        let wish = network::Wish { may_see_sessions: see, may_type: type_into, may_open_sessions: open, ..network::wish(&self.there.store()).unwrap() };
        network::keep_wish(&self.there.store(), &wish).unwrap();
        self.server().look();
    }

    /// A real shell on the server, once it has drawn its prompt and gone
    /// quiet: its id there. (A login shell that is still reading its own
    /// files may throw away what is typed meanwhile.)
    fn a_shell_there(&self) -> String {
        let id = self.there.a_shell_asked_for();
        self.server().look();
        assert_eq!(sessions::read(&self.there.store(), &id).unwrap().state, State::Running);
        until("the shell there drew its prompt", || !screen(self.server(), &id).is_empty());
        self.server().wait(&id, Until::Quiet(Duration::from_millis(400)), Duration::from_secs(20)).unwrap();
        id
    }

    /// A session on the server with no program behind it: the test is the
    /// program. It writes with `terminals::feed`, and reads what was typed
    /// into it with `typed_there`. (Most tests here use one: a real shell
    /// takes a moment to start, and a dozen starting at once slow every
    /// test that waits for one.)
    fn a_session_there_by_hand(&self, number: u32) -> String {
        let id = format!("shell-{number}");
        let session = sessions::Session { id: id.clone(), number, kind: "shell".into(), mode: Mode::Native, folder: self.there.work(), ran: true, run: None, state: State::Running };
        sessions::documents::write(&self.there.store(), &session).unwrap();
        terminals::open(&id, 80, 24);
        terminals::feed(&id, b"$ ");
        id
    }

    /// Call a tool on the client, as its person does: the host has looked
    /// by the time it answers.
    fn call(&self, tool: &str, arguments: serde_json::Value) -> Result<String, String> {
        self.client().call(tool, arguments, &Who::Here)
    }

    /// Attach to the server's session `far`: the id of the session here.
    fn attach(&self, far: &str) -> String {
        let said = self.call("attach_session", json!({ "id": far })).unwrap();
        let (id, rest) = said.split_once(':').unwrap();
        assert_eq!(rest, format!(" attached. It shows {far} on Studio Mac, which runs there"), "{said}");
        id.to_string()
    }

    /// How the session `id` here stands, as its document says.
    fn state(&self, id: &str) -> State {
        sessions::read(&self.here.store(), id).unwrap().state
    }

    /// The line the server page shows of the session `id` here: its
    /// value `name`.
    fn line(&self, id: &str, name: &str) -> String {
        let all = shown::Shown::read(&self.here.store(), None, &mut Vec::new());
        let lines = shown::lines(&all, &LANGUAGES[0]);
        let line = lines.iter().find(|line| line.id == id).expect("a line for it");
        line.values.iter().find(|(known, _)| known == name).map(|(_, words)| words.clone()).unwrap_or_default()
    }

    /// Wait until the screen here shows what the server's does, for at
    /// most 20 seconds: then both are said, with how the link stands.
    fn until_the_same(&self, here: &str, there: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let (ours, theirs) = (screen(self.client(), here), screen(self.server(), there));
            if !theirs.is_empty() && ours == theirs {
                return;
            }
            let state = self.line(here, "state");
            assert!(Instant::now() < deadline, "the screen here never showed what the server's does.\nhere ({state}):\n{ours:?}\nthere:\n{theirs:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn stop(self) {
        let ids: Vec<String> = [&self.here, &self.there].iter().flat_map(|scratch| sessions::documents::all(&scratch.store(), &mut Vec::new())).map(|session| session.id).collect();
        // (Dropped, a host stops.)
        drop(self.client);
        drop(self.server);
        for id in ids {
            terminals::close(&id);
            far::forget(&id);
        }
    }
}

/// Everything typed into the by-hand session `far` on the server and not
/// read yet: nothing reads it but the test.
fn typed_there(far: &str) -> String {
    String::from_utf8_lossy(&terminals::take_waiting(far)).to_string()
}

#[test]
fn a_session_of_the_server_is_attached_shown_and_typed_into_from_here() {
    let two = Two::paired("attach", 22100, ALL);
    let far = two.a_shell_there();
    two.server().type_into(&far, b"echo before-anybody-watched\n").unwrap();
    until("the shell ran it", || screen(two.server(), &far).contains("before-anybody-watched\n"));

    // The server's sessions, as it lists them, and what this device may do.
    let listed = two.call("far_sessions", json!({})).unwrap();
    let mut lines = listed.lines();
    let about = lines.next().unwrap();
    assert!(about.starts_with("Studio Mac at 127.0.0.1:") && about.contains(": 1 session (it opens: shell, claude, codex). This device may see them, type into them and open new ones."), "{about}");
    assert_eq!(lines.next(), Some(format!("{far}  shell  running  work").as_str()));
    // The list is kept for the pairing page, which shows each with a
    // button that attaches to it, by its id there.
    let loaded = crate::state::load(&two.here.store(), &[]);
    assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    let attaches: Vec<String> = loaded.ui.presses(&loaded.data).into_iter().filter(|(_, call)| &*call.tool == "attach_session").map(|(place, call)| format!("{place}: {:?}", call.with)).collect();
    assert_eq!(attaches.len(), 1, "{attaches:?}");
    assert!(attaches[0].starts_with("settings/pairing/") && attaches[0].contains(&format!("Words(\"{far}\")")), "{attaches:?}");

    // Attached: a session here, with an id of this app's own, that names
    // the server by its key's pin and the session by its id there.
    let here = two.attach(&far);
    assert_eq!(here, "shell-22151");
    let kept = sessions::read(&two.here.store(), &here).unwrap();
    assert_eq!((kept.mode, kept.kind.as_str(), kept.folder.as_str(), &kept.state, kept.ran), (Mode::Connect, "shell", "work", &State::Running, true));
    let names = far::read(&two.here.store(), &here).unwrap();
    assert_eq!((names.name.as_str(), names.id.as_str(), names.server.len()), ("Studio Mac", far.as_str(), 43));
    let written = String::from_utf8(two.here.store().read_bytes(&format!("sessions/{here}/session.json")).unwrap().unwrap()).unwrap();
    assert!(!written.contains("token"), "{written}");
    // What its program wrote before anybody watched is on the screen here.
    two.until_the_same(&here, &far);
    assert!(screen(two.client(), &here).contains("before-anybody-watched\n"));

    // Typed here, run there, shown on both: through the host, as the
    // command line and a paired device type.
    two.client().type_into(&here, b"echo from-afar-$((40+2))\n").unwrap();
    assert!(matches!(two.client().wait(&here, Until::Text("from-afar-42".into()), Duration::from_secs(20)), Ok(Waited::Matched { .. })));
    until("the server's own screen shows it too", || screen(two.server(), &far).contains("from-afar-42"));
    two.server().wait(&far, Until::Quiet(Duration::from_millis(300)), Duration::from_secs(20)).unwrap();
    two.until_the_same(&here, &far);
    // The tool reads it as any session's.
    let read = tools::call(&two.here.store(), "read_session", json!({ "id": here })).unwrap();
    assert!(read.contains("from-afar-42"), "{read}");
    // Its card and its line say where it runs.
    let card = two.client().sessions().into_iter().find(|card| card.id == here).unwrap();
    assert_eq!((card.mode, &card.state, card.columns, card.lines), (Mode::Connect, &State::Running, 80, 24));
    assert_eq!((two.line(&here, "mode"), two.line(&here, "state"), two.line(&here, "runs")), ("On Studio Mac".to_string(), "Running".to_string(), format!("{far} on Studio Mac")));

    // Attached again: the same session here, never a second one.
    assert_eq!(two.attach(&far), here);
    assert_eq!(sessions::documents::all(&two.here.store(), &mut Vec::new()).len(), 1);
    assert_eq!(two.call("attach_session", json!({ "id": "shell-9" })), Err(format!("shell-9: no session by that id on Studio Mac (it has {far})")));
    two.stop();
}

#[test]
fn what_the_far_program_asks_its_screen_is_answered_there_and_nothing_is_typed_from_here() {
    let two = Two::paired("answers", 22200, ALL);
    let far = two.a_session_there_by_hand(22201);
    terminals::feed(&far, b"ready\r\n");
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    // The program asks where the cursor is, and then writes on. Its own
    // screen answers, once.
    terminals::feed(&far, b"\x1b[6nasked\r\n");
    until("the question, and what came after it, reached the screen here", || screen(two.client(), &here).contains("asked"));
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(typed_there(&far), "\x1b[2;1R", "one answer, the server's own: none was typed from here");
    assert!(terminals::take_waiting(&here).is_empty(), "and none waits here to be typed later");
    two.stop();
}

#[test]
fn stopping_it_here_asks_the_server_which_refuses_while_its_typing_switch_is_off() {
    let two = Two::paired("stop", 22300, May(true, false, false));
    let far = two.a_session_there_by_hand(22301);
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    // Refused there: nothing is written here, and the session runs on.
    assert_eq!(two.call("stop_session", json!({ "id": here })), Err(format!("{here}: not stopped: {TYPING_OFF}")));
    assert_eq!((two.state(&here), sessions::read(&two.there.store(), &far).unwrap().state), (State::Running, State::Running));
    // Allowed: stopped there, and said so here.
    two.allow(ALL);
    assert_eq!(two.call("stop_session", json!({ "id": here })), Ok(format!("{here}: stopped")));
    assert_eq!(sessions::read(&two.there.store(), &far).unwrap().state, State::Ended(Ended::Stopped));
    assert_eq!(two.state(&here), State::Ended(Ended::Stopped));
    assert_eq!(two.call("stop_session", json!({ "id": here })), Ok(format!("{here}: its program is not running, so there is nothing to stop")));
    two.stop();
}

#[test]
fn forgetting_it_here_leaves_it_running_there_and_removing_it_there_is_asked_for_by_name() {
    let two = Two::paired("forget", 22400, ALL);
    let far = two.a_session_there_by_hand(22401);
    let first = two.attach(&far);
    two.until_the_same(&first, &far);
    assert_eq!(two.call("remove_session", json!({ "id": first })), Ok(format!("{first}: forgotten here. It still runs where it ran: attach to it again to see it")));
    assert!(sessions::documents::all(&two.here.store(), &mut Vec::new()).is_empty());
    assert!(screen(two.client(), &first).is_empty(), "its screen was taken away here");
    // There it runs on: nothing was asked of the server.
    assert_eq!(sessions::read(&two.there.store(), &far).unwrap().state, State::Running);
    assert!(!screen(two.server(), &far).is_empty(), "its screen there stays");

    // Attached again (a new id here), and removed there too, by name.
    let second = two.attach(&far);
    assert_ne!(second, first);
    two.until_the_same(&second, &far);
    two.allow(May(true, false, true));
    assert_eq!(two.call("remove_session", json!({ "id": second, "there": "yes" })), Err(format!("{second}: not removed: {TYPING_OFF}")));
    assert_eq!(two.state(&second), State::Running, "refused there: not forgotten here");
    two.allow(ALL);
    assert_eq!(two.call("remove_session", json!({ "id": second, "there": "yes" })), Ok(format!("{second}: removed here, and on the server it ran on")));
    assert!(sessions::documents::all(&two.there.store(), &mut Vec::new()).is_empty());
    assert!(sessions::documents::all(&two.here.store(), &mut Vec::new()).is_empty());
    two.stop();
}

#[test]
fn the_app_starting_again_attaches_again_and_opens_no_second_session_there() {
    let mut two = Two::paired("again", 22500, ALL);
    let far = two.a_session_there_by_hand(22501);
    let here = two.attach(&far);
    two.client().type_into(&here, b"make\n").unwrap();
    until("what was typed here arrived there", || typed_there(&far) == "make\n");
    terminals::feed(&far, b"make\r\ncompiling...\r\n");
    two.until_the_same(&here, &far);

    // The app here closes, and its screen with it. The far program runs
    // on; the document here asks for it again.
    two.client.take().expect("it ran").stop();
    terminals::close(&here);
    assert_eq!(two.state(&here), State::Asked);
    assert_eq!(sessions::read(&two.there.store(), &far).unwrap().state, State::Running);
    terminals::feed(&far, b"done.\r\n$ ");

    // It starts again: attached again, by itself, to the same session,
    // with all its program wrote meanwhile.
    two.client = Some(two.here.host(nobody()));
    two.client().look();
    assert_eq!(two.state(&here), State::Running);
    two.until_the_same(&here, &far);
    assert_eq!(screen(two.client(), &here), "$ make\ncompiling...\ndone.\n$");
    let there: Vec<String> = sessions::documents::all(&two.there.store(), &mut Vec::new()).into_iter().map(|session| session.id).collect();
    assert_eq!(there, std::slice::from_ref(&far), "no second session was opened there");
    assert_eq!(sessions::documents::all(&two.here.store(), &mut Vec::new()).len(), 1);
    // Attaching again typed nothing; what is typed now arrives as before.
    assert_eq!(typed_there(&far), "");
    two.client().type_into(&here, b"ls\n").unwrap();
    until("what is typed after the restart arrives there", || typed_there(&far) == "ls\n");
    two.stop();
}

#[test]
fn a_session_is_opened_there_from_here_once_the_server_allows_opening() {
    let two = Two::paired("open", 22600, May(true, true, false));
    let asked = json!({ "kind": "shell", "mode": "connect" });
    assert_eq!(two.call("start_session", asked.clone()), Err(OPENING_OFF.to_string()));
    assert!(sessions::documents::all(&two.there.store(), &mut Vec::new()).is_empty() && sessions::documents::all(&two.here.store(), &mut Vec::new()).is_empty());
    // A folder is the server's to choose: one named here is refused, and nothing is sent.
    assert_eq!(two.call("start_session", json!({ "kind": "shell", "mode": "connect", "folder": "~/notes" })), Err("a session on the server starts where the server decides: leave the folder out".to_string()));
    two.allow(ALL);
    let said = two.call("start_session", asked).unwrap();
    assert_eq!(said, "shell-22651: its terminal opens in the app's window, on the server page. It shows shell-22601 on Studio Mac, which runs there");
    let opened = sessions::read(&two.there.store(), "shell-22601").unwrap();
    assert_eq!((opened.mode, &opened.state), (Mode::Native, &State::Running));
    assert_eq!(two.state("shell-22651"), State::Running);
    two.client().type_into("shell-22651", b"echo opened-from-afar-$((6*7))\n").unwrap();
    until("it ran there", || screen(two.server(), "shell-22601").contains("opened-from-afar-42\n"));
    until("and shows here", || screen(two.client(), "shell-22651").contains("opened-from-afar-42\n"));
    // A kind the server has not is the server's to refuse.
    let refused = two.call("start_session", json!({ "kind": "fish", "mode": "connect" })).unwrap_err();
    assert_eq!(refused, "fish: not a session kind this server has (shell, claude, codex).");
    two.stop();
}

#[test]
fn each_switch_that_is_off_on_the_server_is_said_in_a_sentence_to_act_on() {
    let two = Two::paired("switches", 22700, May(false, false, false));
    let far = two.a_session_there_by_hand(22701);
    // Seeing off: nothing is listed, and nothing is attached.
    assert_eq!(two.call("far_sessions", json!({})), Err(SEEING_OFF.to_string()));
    assert_eq!(two.call("attach_session", json!({ "id": far })), Err(SEEING_OFF.to_string()));
    assert!(sessions::documents::all(&two.here.store(), &mut Vec::new()).is_empty());

    // Seeing on, typing off: it is listed with what is off, attached, and shown.
    two.allow(May(true, false, false));
    let listed = two.call("far_sessions", json!({})).unwrap();
    assert!(listed.contains(&format!("This device may see them. But {TYPING_OFF}. But {OPENING_OFF}.")), "{listed}");
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    // Typing is refused there, and whoever typed is told, in the sentence.
    let refused = two.client().type_into(&here, b"echo must-not-run\n").unwrap_err();
    assert_eq!((refused.code, refused.error), (Code::TypingOff, format!("{here}: not typed: {TYPING_OFF}")));
    until("the session's line says so too", || two.line(&here, "state").starts_with("Running. Not taken by Studio Mac: the server has typing into sessions switched off"));
    assert!(two.line(&here, "state").ends_with("18 bytes typed here were not sent."), "{}", two.line(&here, "state"));
    assert_eq!(typed_there(&far), "", "nothing was typed there");

    // Typing on: the next thing typed is taken, and the line is clean again.
    two.allow(May(true, true, false));
    assert_eq!(two.client().type_into(&here, b"echo now-it-runs\n"), Ok(()));
    let mut arrived = String::new();
    until("it arrived there", || {
        arrived.push_str(&typed_there(&far));
        arrived.ends_with('\n')
    });
    assert_eq!(arrived, "echo now-it-runs\n", "and what was refused was never sent later");
    until("the line says it runs", || two.line(&here, "state") == "Running");
    two.stop();
}

#[test]
fn seeing_switched_off_on_the_server_ends_it_here_with_the_sentence_until_the_person_attaches_again() {
    let two = Two::paired("bye", 22800, ALL);
    let far = two.a_session_there_by_hand(22801);
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    // The person at the server switches seeing off.
    two.allow(May(false, true, true));
    until("the session left here, with why", || two.state(&here) == State::Failed(SEEING_OFF.to_string()));
    assert_eq!(two.line(&here, "state"), format!("Not attached: {SEEING_OFF}"));
    assert_eq!(two.line(&here, "open"), "Attach again");
    assert_eq!(two.client().type_into(&here, b"x").unwrap_err().code, Code::NotNow);
    // Switched on again: nothing here tries by itself. (A lost connection
    // is tried again after one second: twice that has passed.)
    two.allow(ALL);
    terminals::feed(&far, b"written while nobody watched\r\n$ ");
    std::thread::sleep(Duration::from_millis(2000));
    two.client().look();
    assert_eq!(two.state(&here), State::Failed(SEEING_OFF.to_string()), "a session that left is not tried again by itself");
    // The person opens it: attached again, its screen whole.
    two.call("set_preferences", json!({ "session": here })).unwrap();
    assert_eq!(two.state(&here), State::Running);
    two.until_the_same(&here, &far);
    assert!(screen(two.client(), &here).contains("written while nobody watched"));
    assert_eq!(typed_there(&far), "", "and nothing was ever typed there");
    two.stop();
}

#[test]
fn the_far_programs_end_is_the_end_here_with_its_code() {
    let two = Two::paired("ended", 22900, ALL);
    let far = two.a_shell_there();
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    two.client().type_into(&here, b"exit 3\n").unwrap();
    assert_eq!(two.client().wait(&here, Until::Ended, Duration::from_secs(20)), Ok(Waited::Ended { ended: Ended::Code(3) }));
    assert_eq!(two.state(&here), State::Ended(Ended::Code(3)));
    assert_eq!(sessions::read(&two.there.store(), &far).unwrap().state, State::Ended(Ended::Code(3)));
    assert_eq!(two.line(&here, "state"), "Ended with exit code 3");
    two.stop();
}

#[test]
fn a_lost_connection_is_said_in_the_sessions_line_and_found_again_with_the_screen_whole_and_nothing_typed_meanwhile_sent() {
    let mut two = Two::paired("lost", 23000, ALL);
    // A session with no program: its terminal outlives the server's host,
    // as a program runs on while its server's network is away.
    let far = two.a_session_there_by_hand(23001);
    let far = far.as_str();
    terminals::feed(far, b"make\r\ncompiling...\r\n");
    let here = two.attach(far);
    two.until_the_same(&here, far);

    // The server is out of reach.
    two.server.take().expect("it ran").stop();
    until("the line says it is being found again", || two.line(&here, "state").starts_with("Reconnecting to Studio Mac: "));
    assert_eq!(two.state(&here), State::Running, "its document still says it runs: it is tried again");
    // Typed meanwhile: refused, said to whoever typed, and counted in the line.
    let refused = two.client().type_into(&here, b"echo typed-into-nothing\n").unwrap_err();
    assert!(refused.error.starts_with(&format!("{here}: not typed: Not sent: the connection to Studio Mac is lost.")), "{}", refused.error);
    until("the line says what was not sent", || two.line(&here, "state").ends_with("24 bytes typed here were not sent."));
    // Its program writes on, unseen.
    terminals::feed(far, b"done.\r\n$ ");

    // In reach again, at the same address, with the same key: found by
    // itself, and the screen here is whole again.
    two.server = Some(two.there.host(nobody()));
    two.server().look();
    until("the line says it runs, and what was not sent", || two.line(&here, "state") == "Running. 24 bytes typed here were not sent.");
    two.until_the_same(&here, far);
    assert!(screen(two.client(), &here).ends_with("done.\n$"), "{}", screen(two.client(), &here));
    // Nothing typed while it was away is typed now.
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(typed_there(far), "", "old keys were sent after the connection came back");
    // What is typed from now on is, and the line is clean again.
    assert_eq!(two.client().type_into(&here, b"ls\n"), Ok(()));
    until("the new keys arrived there", || typed_there(far) == "ls\n");
    until("the line says it runs", || two.line(&here, "state") == "Running");
    two.stop();
}

#[test]
fn when_the_servers_app_closes_its_session_ends_here_with_why_and_is_not_tried_again() {
    let mut two = Two::paired("closed", 23200, ALL);
    let far = two.a_shell_there();
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    // The server's app closes, and its shell and its screen with it. (The
    // screens are this whole test process's, so the one a real server
    // would lose with its process is taken away by hand.) Then it starts again.
    two.server.take().expect("it ran").stop();
    terminals::close(&far);
    two.server = Some(two.there.host(nobody()));
    two.server().look();
    assert_eq!(sessions::read(&two.there.store(), &far).unwrap().state, State::Closed);
    // Here the session ends, with a sentence. Which one depends on what
    // arrived last from the closing server: that its program ended (and
    // then nobody answered how), or nothing, and then that its terminal is
    // not open there any more.
    let closed = format!("{far}: its terminal is not open, so there is no screen");
    let ended = format!("{far}: its program ended on Studio Mac (");
    until("the session ended here, with why", || matches!(two.state(&here), State::Failed(why) if why == closed || why.starts_with(&ended)));
    let State::Failed(why) = two.state(&here) else { panic!("it ended") };
    assert_eq!(two.line(&here, "state"), format!("Not attached: {why}"));
    // Not tried again by itself.
    std::thread::sleep(Duration::from_millis(1500));
    two.client().look();
    assert_eq!(two.state(&here), State::Failed(why));
    two.stop();
}

/// How long a key typed here takes to its echo on the screen here, through
/// the server, on this machine: printed, not asserted. Run it by name,
/// with `--ignored --nocapture`.
///
/// `cat` runs in a real shell on the server, so each line typed comes back
/// twice: echoed by the terminal, and written by `cat`. The clock starts
/// before the key is left for this host's pump (`Host::type_into`, as the
/// command line and the window's keys leave one) and stops when the screen
/// here shows the line, looked at every 200 millionths of a second.
/// (`type_into` itself comes back later, once the server has answered the
/// keys: the screen is looked at from another thread meanwhile.)
#[test]
#[ignore = "a measurement, not a check: it prints the delays"]
fn the_delay_from_a_key_typed_here_to_its_echo_on_the_screen_here() {
    let two = Two::paired("delay", 23100, ALL);
    let far = two.a_shell_there();
    let here = two.attach(&far);
    two.until_the_same(&here, &far);
    two.client().type_into(&here, b"cat\n").unwrap();
    two.server().wait(&far, Until::Quiet(Duration::from_millis(500)), Duration::from_secs(20)).unwrap();
    let mut delays = Vec::new();
    for round in 0..20 {
        // Quiet between rounds, so half of them start from pumps that sleep.
        std::thread::sleep(Duration::from_millis(if round % 2 == 0 { 1200 } else { 50 }));
        let line = format!("key-{round}-typed");
        let (watched, shown_line) = (here.clone(), line.clone());
        let began = Instant::now();
        let watching = std::thread::spawn(move || {
            loop {
                if terminals::read(&watched, |terminal| terminal.screen.text().contains(&shown_line)).unwrap_or(false) {
                    return began.elapsed();
                }
                assert!(began.elapsed() < Duration::from_secs(20), "the echo never showed");
                std::thread::sleep(Duration::from_micros(200));
            }
        });
        two.client().type_into(&here, format!("{line}\n").as_bytes()).unwrap();
        delays.push(watching.join().unwrap());
    }
    delays.sort();
    println!("a key typed here to its echo on the screen here, through the server, 20 keys: median {:?}, slowest {:?}, fastest {:?}", delays[10], delays[19], delays[0]);
    two.stop();
}
