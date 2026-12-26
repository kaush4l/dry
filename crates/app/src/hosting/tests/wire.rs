//! Sessions on the wire: a host's terminals as a program on its machine
//! and a paired device reach them, through the host's own server.
//!
//! ```text
//!   LocalHost (the host's file) ── POST /v1/call start_session ──► the shell runs, with nobody else telling the host to look
//!        ├── POST …/keys, POST /v1/wait, GET …/screen ──► what was typed ran, and the screen shows it
//!        └── GET …/output ──► `screen`, then `bytes` as the program writes, then `ended`
//!   a paired device ── the same routes ──► refused until the person's switch for each is on
//! ```
//!
//! The requests are real: each goes over TLS to the server the host holds,
//! with the client the command line will use (`dry_client::LocalHost`). A
//! paired device is the same client holding the token its pairing gave it:
//! the server takes it for a device, never for local, whatever address it
//! comes from. The shells are real too.
//!
//! What the server makes of each request's parts, and every refusal's
//! code, is tested in the server's own crate with a scripted app; here it
//! is the real app behind it.

use std::collections::VecDeque;
use std::io::Read;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use dry_client::LocalHost;
use dry_core::instances::Who;
use dry_core::machine::{Ended, Mode};
use dry_core::remote::{Code, Invite, ListedSessions, Opened, Output, Problem, Reader, ScreenText, Until, Waited};
use dry_core::terminal::Screen;
use serde_json::{Value, json};

use super::super::local::{self, Reached};
use super::{Scratch, nobody, until};
use crate::hosting::Host;
use crate::sessions::{self, Session, State, documents};
use crate::{network, terminals, tools};

/// The host of this state, as a program on its machine reaches it now.
fn reached(scratch: &Scratch) -> Reached {
    local::read(&scratch.state()).unwrap().expect("the host wrote its file")
}

fn here(scratch: &Scratch) -> LocalHost {
    reached(scratch).host().unwrap()
}

/// Switch the server on, pair a device with the code it shows, and give
/// the device as it reaches the host: with its own token.
fn a_paired_device(scratch: &Scratch, host: &Host) -> LocalHost {
    let pairing = network::Wish { on: true, port: 0, pairing: Some(tools::seconds_now()), ..network::wish(&scratch.store()).unwrap() };
    network::keep_wish(&scratch.store(), &pairing).unwrap();
    host.look();
    let invite = Invite::read(&host.server().invite.expect("a code is open").link).unwrap();
    let paired = dry_client::pair(&invite, "phone").unwrap();
    Reached { token: paired.token, ..reached(scratch) }.host().unwrap()
}

fn keys(typed: &str) -> Value {
    json!({ "bytes": STANDARD.encode(typed) })
}

/// The status of an answer, and the code of its refusal.
fn refused(reply: &dry_client::Reply) -> (u16, Code) {
    (reply.status, serde_json::from_str::<Problem>(&reply.body).unwrap_or_else(|_| panic!("no refusal: {reply:?}")).code)
}

/// A stream of one session's output being read, event by event.
struct Following {
    body: Box<dyn Read + Send>,
    reader: Reader,
    read: VecDeque<Output>,
}

impl Following {
    fn open(from: &LocalHost, id: &str) -> Following {
        let body = from.stream(&format!("/v1/sessions/{id}/output")).unwrap();
        Following { body, reader: Reader::new(), read: VecDeque::new() }
    }

    /// The next event; `None` once the server ended the stream.
    fn next(&mut self) -> Option<Output> {
        let mut chunk = [0u8; 16 * 1024];
        while self.read.is_empty() {
            let count = self.body.read(&mut chunk).expect("the stream reads");
            if count == 0 {
                return None;
            }
            for (name, data) in self.reader.feed(&chunk[..count]) {
                self.read.extend(Output::read(&name, &data).unwrap());
            }
        }
        self.read.pop_front()
    }
}

/// A screen as a watcher keeps it: each event of a stream written to it.
struct Watcher {
    screen: Screen,
    seen: u64,
}

impl Watcher {
    /// A watcher that read a stream's first event, which must be the screen.
    fn of(first: Option<Output>) -> Watcher {
        let Some(Output::Screen(painted)) = first else { panic!("a stream starts with the screen, not {first:?}") };
        let mut screen = Screen::new(painted.columns, painted.lines);
        screen.write(&painted.repaint);
        Watcher { screen, seen: painted.seq }
    }

    fn take(&mut self, output: Output) {
        match output {
            Output::Screen(painted) => {
                self.screen = Screen::new(painted.columns, painted.lines);
                self.screen.write(&painted.repaint);
                self.seen = painted.seq;
            }
            Output::Bytes(wrote) => {
                assert_eq!(wrote.seq, self.seen + wrote.bytes.len() as u64, "bytes follow those before, with none missing");
                assert!(wrote.bytes.len() <= dry_core::remote::MOST_WROTE);
                self.screen.write(&wrote.bytes);
                self.seen = wrote.seq;
            }
            other => panic!("the stream said {other:?} while its program ran"),
        }
    }

    /// Read on until the watcher has every byte up to the count `fed`.
    fn catch_up(&mut self, following: &mut Following, fed: u64) {
        while self.seen < fed {
            self.take(following.next().expect("the stream goes on"));
        }
    }
}

/// What the host's own screen of `id` shows: its text, its title, where
/// its cursor is, and the count of bytes it was fed.
fn hosts(id: &str) -> (String, String, String, u64) {
    terminals::read(id, |terminal| (terminal.screen.text(), terminal.screen.title().to_string(), format!("{:?}", terminal.screen.cursor()), terminal.fed())).unwrap()
}

fn watchers(watcher: &Watcher) -> (String, String, String, u64) {
    (watcher.screen.text(), watcher.screen.title().to_string(), format!("{:?}", watcher.screen.cursor()), watcher.seen)
}

/// A session kept as running, with a terminal the test feeds by hand: no
/// program, so every byte is the test's own.
fn a_session_fed_by_hand(scratch: &Scratch, id: &str, number: u32, size: (usize, usize)) {
    let session = Session { id: id.into(), number, kind: "shell".into(), mode: Mode::Native, folder: scratch.work(), ran: true, run: None, state: State::Running };
    documents::write(&scratch.store(), &session).unwrap();
    terminals::open(id, size.0, size.1);
}

#[test]
fn a_tool_called_through_the_server_starts_the_program_at_once_and_what_is_typed_is_waited_for_and_read() {
    let scratch = Scratch::new("wire-call", 8200);
    let host = scratch.host(nobody());
    host.look();
    let here = here(&scratch);

    // The tool only writes the session down; the host looks because the
    // server asked it to, and the answer comes after it has. Nobody else
    // tells the host anything.
    let said = here.call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
    assert_eq!(said, "shell-8201: its terminal opens in the app's window, on the server page");
    let runs = sessions::read(&scratch.store(), "shell-8201").unwrap();
    assert_eq!((&runs.state, runs.ran, host.alive()), (&State::Running, true, 1), "it runs by the time the call is answered");
    // A tool that refuses says so in its own words.
    assert_eq!(here.call("start_session", json!({ "kind": "fish" })), Err("fish: not a session kind there is (shell, claude, codex)".to_string()));
    assert_eq!(here.call("no_such_tool", json!({})), Err("no_such_tool: no tool by that name".to_string()));

    // Typed, waited for, read.
    assert_eq!(here.post("/v1/sessions/shell-8201/keys", &keys("echo it-is-$((40+2))\n")).unwrap().status, 200);
    let shown = here.wait("shell-8201", &Until::Text("it-is-42".into()), 20.0).unwrap();
    assert!(matches!(&shown, Waited::Matched { text } if text.contains("it-is-42")), "{shown:?}");
    let screen: ScreenText = serde_json::from_str(&here.get("/v1/sessions/shell-8201/screen").unwrap().body).unwrap();
    assert!(screen.text.contains("it-is-42") && !screen.ended && screen.seq > 0, "{screen:?}");
    assert_eq!((screen.id.as_str(), screen.columns, screen.lines), ("shell-8201", 80, 24));
    // What the screen never shows is waited for only as long as asked.
    let began = Instant::now();
    assert_eq!(here.wait("shell-8201", &Until::Text("never-shown-here".into()), 0.3), Ok(Waited::TimedOut));
    assert!(began.elapsed() >= Duration::from_millis(300) && began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    // A shell at its prompt goes quiet.
    assert_eq!(here.wait("shell-8201", &Until::Quiet(Duration::from_millis(300)), 20.0), Ok(Waited::Quiet));
    // A local program is told the whole folder, and needs no switch.
    let listed: ListedSessions = serde_json::from_str(&here.get("/v1/sessions").unwrap().body).unwrap();
    assert_eq!((listed.sessions.len(), listed.sessions[0].folder.as_str(), listed.kinds), (1, scratch.work().as_str(), vec!["shell".to_string(), "claude".into(), "codex".into()]));
    assert_eq!(network::wish(&scratch.store()).map(|wish| (wish.may_see_sessions, wish.may_type, wish.may_open_sessions)), Ok((false, false, false)));

    // Told to leave: the wait says how it ended, as the host wrote it down.
    assert_eq!(here.post("/v1/sessions/shell-8201/keys", &keys("exit 3\n")).unwrap().status, 200);
    assert_eq!(here.wait("shell-8201", &Until::Ended, 20.0), Ok(Waited::Ended { ended: Ended::Code(3) }));
    assert_eq!(refused(&here.post("/v1/sessions/shell-8201/keys", &keys("ls\n")).unwrap()), (409, Code::NotNow));
    // Opened again through its route, it runs again by the time that is answered.
    assert_eq!(here.post("/v1/sessions/shell-8201/open", &json!({})).unwrap().status, 200);
    assert_eq!(sessions::read(&scratch.store(), "shell-8201").unwrap().state, State::Running);
    // Removed: its program is ended and its screen taken away, at once.
    assert_eq!(here.post("/v1/sessions/shell-8201/remove", &json!({})).unwrap().status, 200);
    assert_eq!((terminals::changes("shell-8201"), host.alive()), (None, 0));
    assert_eq!(refused(&here.get("/v1/sessions/shell-8201/screen").unwrap()), (404, Code::NotFound));
    host.stop();
}

#[test]
fn whoever_holds_the_host_calls_a_tool_waits_and_reads_by_a_count_through_it() {
    let scratch = Scratch::new("wire-host", 8300);
    let host = scratch.host(nobody());
    // No look: `call` looks itself, after the tool wrote.
    let said = host.call("start_session", json!({ "kind": "shell", "folder": scratch.work() }), &Who::Here);
    assert_eq!(said, Ok("shell-8301: its terminal opens in the app's window, on the server page".to_string()));
    assert_eq!((sessions::read(&scratch.store(), "shell-8301").unwrap().state, host.alive()), (State::Running, 1));
    // A paired device calls no tool, whatever the tool: nothing is written.
    let phone = Who::Device { id: "d1".into(), name: "phone".into() };
    let refused = host.call("start_session", json!({ "kind": "shell", "folder": "/" }), &phone).unwrap_err();
    assert!(refused.starts_with("start_session: a paired device calls no tool"), "{refused}");
    assert_eq!(host.sessions().len(), 1);

    // What its program writes is read by a count: every byte once, in order.
    let before = host.read("shell-8301").unwrap();
    host.type_into("shell-8301", b"echo counted-$((20+3))\n").unwrap();
    let shown = host.wait("shell-8301", Until::Text("counted-23".into()), Duration::from_secs(20)).unwrap();
    assert!(matches!(&shown, Waited::Matched { text } if text.contains("counted-23")), "{shown:?}");
    let since = host.since("shell-8301", before.seq).unwrap();
    assert!(!since.lost && since.at > before.seq && String::from_utf8_lossy(&since.bytes).contains("counted-23"), "{since:?}");
    assert_eq!(host.since("shell-8301", since.at).map(|none| (none.bytes.len(), none.lost)), Some((0, false)), "nothing more since");
    // A count from before the ring began, or of no session: lost, or none.
    assert_eq!(host.since("shell-8399", 0), None);
    assert!(host.since("shell-8301", since.at + 1_000_000).unwrap().lost);

    assert_eq!(host.wait("shell-8301", Until::Text("never-shown-here".into()), Duration::from_millis(100)), Ok(Waited::TimedOut));
    assert_eq!(host.wait("shell-8399", Until::Ended, Duration::from_secs(1)).unwrap_err().code, Code::NotFound);
    assert_eq!(host.wait("shell-8301", Until::Reply, Duration::from_secs(1)).unwrap_err().code, Code::BadRequest);
    host.type_into("shell-8301", b"exit 0\n").unwrap();
    assert_eq!(host.wait("shell-8301", Until::Ended, Duration::from_secs(20)), Ok(Waited::Ended { ended: Ended::Code(0) }));
    host.stop();
    terminals::close("shell-8301");
}

#[test]
fn a_paired_device_is_refused_each_thing_until_the_persons_switch_for_it_is_on() {
    let scratch = Scratch::new("wire-switches", 8400);
    let host = scratch.host(nobody());
    host.look();
    here(&scratch).call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
    let device = a_paired_device(&scratch, &host);
    // The owner's own caller, at the address the server has now.
    let here = here(&scratch);

    let screen = || device.get("/v1/sessions/shell-8401/screen").unwrap();
    let typed = |keys_typed: &str| device.post("/v1/sessions/shell-8401/keys", &keys(keys_typed)).unwrap();
    let open = || device.post("/v1/sessions", &json!({ "kind": "shell" })).unwrap();

    // All three are off until switched on: each is refused with its own code.
    assert_eq!(refused(&device.get("/v1/sessions").unwrap()), (403, Code::SeeingOff));
    assert_eq!(refused(&screen()), (403, Code::SeeingOff));
    assert_eq!(device.stream("/v1/sessions/shell-8401/output").err(), Some("Seeing the server's sessions from another device is switched off on the server.".to_string()));
    assert_eq!(refused(&typed("echo from-a-device\n")), (403, Code::TypingOff));
    assert_eq!(refused(&device.post("/v1/sessions/shell-8401/size", &json!({ "columns": 100, "lines": 30 })).unwrap()), (403, Code::TypingOff));
    assert_eq!(refused(&device.post("/v1/sessions/shell-8401/stop", &json!({})).unwrap()), (403, Code::TypingOff));
    assert_eq!(refused(&device.post("/v1/sessions/shell-8401/remove", &json!({})).unwrap()), (403, Code::TypingOff));
    assert_eq!(refused(&open()), (403, Code::OpeningOff));
    assert_eq!(refused(&device.post("/v1/sessions/shell-8401/open", &json!({})).unwrap()), (403, Code::OpeningOff));
    // And what only the person at this machine asks, it is never let.
    assert_eq!(refused(&device.post("/v1/call", &json!({ "tool": "allow_typing", "arguments": { "answer": "yes" } })).unwrap()), (401, Code::NotPaired));
    assert_eq!(refused(&device.post("/v1/wait", &json!({ "id": "shell-8401", "until": "ended", "seconds": 0 })).unwrap()), (401, Code::NotPaired));
    assert_eq!(network::wish(&scratch.store()).map(|wish| wish.may_type), Ok(false));
    assert_eq!((host.sessions().len(), host.alive()), (1, 1), "nothing a device asked was done");
    assert!(!host.read("shell-8401").unwrap().text.contains("from-a-device"));

    // Seeing, switched on by the person: the list (a folder's name only),
    // the screen; still no typing, and no opening.
    here.call("allow_seeing_sessions", json!({ "answer": "yes" })).unwrap();
    let listed: ListedSessions = serde_json::from_str(&device.get("/v1/sessions").unwrap().body).unwrap();
    assert_eq!((listed.sessions[0].id.as_str(), listed.sessions[0].folder.as_str()), ("shell-8401", "work"));
    assert_eq!(screen().status, 200);
    assert_eq!(refused(&typed("echo from-a-device\n")), (403, Code::TypingOff));
    assert_eq!(refused(&open()), (403, Code::OpeningOff));

    // Typing: what the device types runs, as the person.
    here.call("allow_typing", json!({ "answer": "yes" })).unwrap();
    assert_eq!(typed("echo from-a-device-$((1+1))\n").status, 200);
    until("the device's line ran", || host.read("shell-8401").unwrap().text.contains("from-a-device-2"));
    assert_eq!(device.post("/v1/sessions/shell-8401/size", &json!({ "columns": 100, "lines": 30 })).unwrap().status, 200);
    assert_eq!(host.read("shell-8401").map(|read| (read.columns, read.lines)), Ok((100, 30)));
    assert_eq!(refused(&open()), (403, Code::OpeningOff));

    // Opening: a kind, and nothing else. It starts in the home folder, and
    // runs by the time the device is answered.
    here.call("allow_opening_sessions", json!({ "answer": "yes" })).unwrap();
    for named in [json!({ "kind": "shell", "folder": scratch.work() }), json!({ "kind": "shell", "command": ["sh", "-c", "id"] }), json!({ "kind": "sh -c id" })] {
        assert_eq!(refused(&device.post("/v1/sessions", &named).unwrap()), (400, Code::BadRequest), "{named}");
    }
    assert_eq!(host.sessions().len(), 1, "an opening that named more opened nothing");
    let opened: Opened = serde_json::from_str(&open().body).unwrap();
    assert_eq!(opened.id, "shell-8402");
    let started = sessions::read(&scratch.store(), "shell-8402").unwrap();
    let home = std::fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap();
    assert_eq!((&started.state, started.folder.as_str(), host.alive()), (&State::Running, home.to_string_lossy().as_ref(), 2));

    // Switched off again, each is refused again from the next request on.
    here.call("allow_typing", json!({ "answer": "no" })).unwrap();
    assert_eq!(refused(&typed("echo again\n")), (403, Code::TypingOff));
    here.call("allow_typing", json!({ "answer": "yes" })).unwrap();
    // A device stops and removes with the typing switch: both end a program.
    assert_eq!(device.post("/v1/sessions/shell-8402/stop", &json!({})).unwrap().status, 200);
    assert_eq!(sessions::read(&scratch.store(), "shell-8402").unwrap().state, State::Ended(Ended::Stopped));
    assert_eq!(device.post("/v1/sessions/shell-8402/remove", &json!({})).unwrap().status, 200);
    assert_eq!((host.sessions().len(), host.alive()), (1, 1));
    host.stop();
    terminals::close("shell-8401");
}

#[test]
fn a_tool_that_moves_the_server_has_run_and_the_host_answers_at_its_new_address() {
    let scratch = Scratch::new("wire-moved", 8900);
    let host = scratch.host(nobody());
    // (A port the system picks, so no test meets another's.)
    network::keep_wish(&scratch.store(), &network::Wish { port: 0, ..network::Wish::default() }).unwrap();
    host.look();
    let before = reached(&scratch);
    // Switching the server on stops the listener this very call came in
    // on, and starts another: the host's thread waits for the server's
    // thread to end, so the server must not be waiting for the host.
    let said = before.host().unwrap().call("serve", json!({ "on": "yes" }));
    // The tool has run, whatever became of its answer on the way back.
    assert_eq!(network::wish(&scratch.store()).map(|wish| wish.on), Ok(true));
    assert!(matches!(&said, Ok(done) if done == "the server is to listen on port 0") || said.is_err(), "{said:?}");
    // The host went on: it says where it listens now, and answers there.
    until("the host wrote where it listens now", || local::read(&scratch.state()).ok().flatten().is_some_and(|now| now.port != before.port));
    let now = here(&scratch);
    assert_eq!(now.hello().map(|greeted| greeted.local), Ok(true));
    assert_eq!(host.server().listening, Some(format!("127.0.0.1:{}", now.port)));
    // And off again, the same way.
    let _ = now.call("serve", json!({ "on": "no" }));
    until("the host listens for this machine alone again", || host.server().listening.is_none() && host.server().local.is_some());
    assert_eq!(here(&scratch).call("allow_typing", json!({ "answer": "no" })), Ok("only this machine types into the sessions here".to_string()));
    host.stop();
}

/// What a program writes, with all a screen must read rightly: colours, a
/// letter of two bytes and one of three, a title, a clear and a cursor move.
const TRANSCRIPT: &[u8] = b"$ ls --color\r\n\x1b[1;34mdocs\x1b[0m  \x1b[32mnotes.txt\x1b[0m\r\n$ echo caf\xc3\xa9 \xe2\x9c\x93\r\ncaf\xc3\xa9 \xe2\x9c\x93\r\n\x1b]0;my title\x07$ cat long\r\n0123456789abcdefghijklmnopqrstuvwxyz0123456789\r\n\x1b[2J\x1b[3;5Hmoved \x1b[7mhere\x1b[27m\x1b[1;1H";

#[test]
fn a_watcher_that_connects_at_any_byte_ends_with_the_same_screen_as_the_hosts() {
    let scratch = Scratch::new("wire-cut", 8500);
    let host = scratch.host(nobody());
    host.look();
    let here = here(&scratch);
    a_session_fed_by_hand(&scratch, "shell-8501", 8501, (40, 6));
    // Every place a watcher may join: after any byte, so inside each
    // control code and inside each letter of several bytes too.
    for cut in 0..=TRANSCRIPT.len() {
        // A new program under the same id: an empty screen, the count going on.
        terminals::open("shell-8501", 40, 6);
        terminals::feed("shell-8501", &TRANSCRIPT[..cut]);
        let mut following = Following::open(&here, "shell-8501");
        let mut watcher = Watcher::of(following.next());
        // What the watcher has at once is what the host shows at the cut.
        let at_the_cut = hosts("shell-8501");
        assert_eq!((watcher.screen.text(), watcher.seen), (at_the_cut.0, at_the_cut.3), "joined after byte {cut}");
        // The rest arrives as bytes, and brings both to the same screen.
        terminals::feed("shell-8501", &TRANSCRIPT[cut..]);
        watcher.catch_up(&mut following, hosts("shell-8501").3);
        assert_eq!(watchers(&watcher), hosts("shell-8501"), "joined after byte {cut}");
    }
    assert_eq!(hosts("shell-8501").1, "my title");
    assert!(hosts("shell-8501").0.ends_with("moved here"), "{:?}", hosts("shell-8501").0);
    host.stop();
    terminals::close("shell-8501");
}

#[test]
fn a_watcher_behind_the_ring_gets_a_screen_and_one_of_another_size_too() {
    let scratch = Scratch::new("wire-behind", 8600);
    let host = scratch.host(nobody());
    host.look();
    let here = here(&scratch);
    a_session_fed_by_hand(&scratch, "shell-8601", 8601, (40, 6));
    terminals::feed("shell-8601", b"first line\r\n");
    let mut following = Following::open(&here, "shell-8601");
    let mut watcher = Watcher::of(following.next());
    assert_eq!(watcher.screen.text(), "first line");

    // More than the ring keeps is written in one go, before the stream
    // can read any of it: the bytes after the watcher's count are gone.
    let mut flood = vec![b'x'; 300 * 1024];
    flood.extend_from_slice(b"\r\nlast line");
    terminals::feed("shell-8601", &flood);
    let next = following.next().unwrap();
    assert!(matches!(&next, Output::Screen(painted) if painted.seq == hosts("shell-8601").3), "a screen, not bytes: {next:?}");
    watcher.take(next);
    assert_eq!(watchers(&watcher), hosts("shell-8601"));
    assert!(watcher.screen.text().ends_with("last line"));

    // The screen takes another size: painted again for that size, and
    // what is written after is read on a screen as wide as the host's.
    here.post("/v1/sessions/shell-8601/size", &json!({ "columns": 20, "lines": 5 })).unwrap();
    terminals::feed("shell-8601", b"\r\nafter the resize, a line longer than twenty");
    let next = following.next().unwrap();
    assert!(matches!(&next, Output::Screen(painted) if (painted.columns, painted.lines) == (20, 5)), "{next:?}");
    watcher.take(next);
    watcher.catch_up(&mut following, hosts("shell-8601").3);
    assert_eq!(watchers(&watcher), hosts("shell-8601"));
    host.stop();
    terminals::close("shell-8601");
}

#[test]
fn a_devices_stream_carries_a_real_shell_is_cut_when_seeing_goes_off_and_ends_when_the_program_does() {
    let scratch = Scratch::new("wire-stream", 8700);
    let host = scratch.host(nobody());
    host.look();
    here(&scratch).call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
    let all = network::Wish { may_see_sessions: true, may_type: true, ..network::wish(&scratch.store()).unwrap() };
    network::keep_wish(&scratch.store(), &all).unwrap();
    let device = a_paired_device(&scratch, &host);
    let here = here(&scratch);

    // The device follows the shell, types into it, and sees what it wrote.
    let mut following = Following::open(&device, "shell-8701");
    let mut watcher = Watcher::of(following.next());
    assert_eq!(device.post("/v1/sessions/shell-8701/keys", &keys("echo on-the-wire-$((6*7))\n")).unwrap().status, 200);
    while !watcher.screen.text().contains("on-the-wire-42") {
        watcher.take(following.next().expect("the stream goes on"));
    }
    // Once the shell is quiet, the two screens are the same.
    assert_eq!(here.wait("shell-8701", &Until::Quiet(Duration::from_millis(400)), 20.0), Ok(Waited::Quiet));
    watcher.catch_up(&mut following, hosts("shell-8701").3);
    assert_eq!(watchers(&watcher), hosts("shell-8701"));

    // The person switches seeing off: the stream is cut, with why.
    here.call("allow_seeing_sessions", json!({ "answer": "no" })).unwrap();
    let mut last = following.next();
    // (Bytes the shell wrote before the switch may still be on their way.)
    while matches!(last, Some(Output::Bytes(_))) {
        last = following.next();
    }
    assert!(matches!(&last, Some(Output::Bye(problem)) if problem.code == Code::SeeingOff), "{last:?}");
    assert_eq!(following.next(), None, "the stream ended");

    // On again: a new stream starts with the screen as it is, and ends
    // with `ended` when the shell does.
    here.call("allow_seeing_sessions", json!({ "answer": "yes" })).unwrap();
    let mut following = Following::open(&device, "shell-8701");
    let mut watcher = Watcher::of(following.next());
    assert!(watcher.screen.text().contains("on-the-wire-42"));
    assert_eq!(device.post("/v1/sessions/shell-8701/keys", &keys("exit\n")).unwrap().status, 200);
    let over = loop {
        match following.next() {
            Some(Output::Ended(over)) => break over,
            Some(output) => watcher.take(output),
            None => panic!("the stream ended without saying the program did"),
        }
    };
    assert_eq!((over.seq, watcher.seen), (hosts("shell-8701").3, over.seq), "every byte it wrote came before its end");
    assert_eq!(following.next(), None);
    // A removed device's stream is cut too.
    assert_eq!(here.wait("shell-8701", &Until::Ended, 20.0), Ok(Waited::Ended { ended: Ended::Code(0) }));
    let mut following = Following::open(&device, "shell-8701");
    assert!(matches!(following.next(), Some(Output::Screen(_))));
    assert!(matches!(following.next(), Some(Output::Ended(_))), "an ended session: its screen, then its end");
    host.stop();
    terminals::close("shell-8701");
}

/// How long a key takes from a device to the echo on the device's stream,
/// on this machine: printed, not asserted. Run it by name, with
/// `--ignored --nocapture`.
///
/// `cat` runs in a real shell, so each line typed comes back twice: once
/// echoed by the terminal, once written by `cat`. The clock starts before
/// the `keys` request is sent (a new TLS connection each time, as
/// `LocalHost` makes) and stops when a `bytes` event holding the line
/// arrives on a stream that was open all along, read on a thread of its own.
#[test]
#[ignore = "a measurement, not a check: it prints the delays"]
fn the_delay_from_a_key_to_its_echo_on_the_stream() {
    let scratch = Scratch::new("wire-delay", 8800);
    let host = scratch.host(nobody());
    host.look();
    let here = here(&scratch);
    here.call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
    here.post("/v1/sessions/shell-8801/keys", &keys("cat\n")).unwrap();
    here.wait("shell-8801", &Until::Quiet(Duration::from_millis(500)), 20.0).unwrap();

    let mut following = Following::open(&here, "shell-8801");
    assert!(matches!(following.next(), Some(Output::Screen(_))));
    let (arrived, arrivals) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        while let Some(output) = following.next() {
            if let Output::Bytes(wrote) = output {
                let _ = arrived.send((Instant::now(), String::from_utf8_lossy(&wrote.bytes).to_string()));
            }
        }
    });
    let mut delays = Vec::new();
    let mut posts = Vec::new();
    for round in 0..20 {
        // Quiet between rounds, so each starts from a pump that sleeps.
        std::thread::sleep(Duration::from_millis(if round % 2 == 0 { 1200 } else { 50 }));
        let line = format!("key-{round}-typed");
        let began = Instant::now();
        here.post("/v1/sessions/shell-8801/keys", &keys(&format!("{line}\n"))).unwrap();
        posts.push(began.elapsed());
        loop {
            let (at, text) = arrivals.recv_timeout(Duration::from_secs(20)).expect("the echo arrives");
            if text.contains(&line) {
                delays.push(at.saturating_duration_since(began));
                break;
            }
        }
    }
    delays.sort();
    posts.sort();
    println!("key to echo on the stream, 20 keys: median {:?}, slowest {:?}, fastest {:?}", delays[10], delays[19], delays[0]);
    println!("of which the keys request itself, with its new TLS connection: median {:?}, slowest {:?}", posts[10], posts[19]);
    host.stop();
    terminals::close("shell-8801");
}
