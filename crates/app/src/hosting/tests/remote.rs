//! The remote control, end to end: the app's own tools and documents
//! behind the host's real server, and a phone that is the client the
//! command line uses, holding the token its pairing gave it.
//!
//! ```text
//!   the Mac: tool pair_device {open: yes, as: watch} ──► wish.json ──► the host looks ──► a code that carries the grant
//!   the phone: POST /v1/pair with that code ──► devices.json: d1, remote, watch ──► its token
//!   the phone: GET screen 200 · POST keys 403 watch_only        (whatever the switches say)
//!   the Mac: tool grant_device {id: d1, grant: control} ──► devices.json ──► the very next key is typed
//!   a second phone pairs as the remote ──► d1 is gone from devices.json: 401, and its stream ends
//!   the Mac: tool forget_device ──► the second one is gone too
//! ```
//!
//! The host's server listens on this machine alone here (`lan: false`), as
//! in every test of this folder: the real flow listens for the home
//! network, and a test that did would ask the machine's firewall about the
//! test program. Everything else is as it runs: TLS, the pairing code, the
//! documents on disk. Sessions here are numbered 24100 and up.

use dry_core::ui::LANGUAGES;
use std::io::Read;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use dry_client::LocalHost;
use dry_core::machine::Mode;
use dry_core::remote::{Code, Grant, Invite, Problem};
use serde_json::{Value, json};

use super::super::local::{self, Reached};
use super::{Scratch, nobody};
use crate::hosting::Host;
use crate::sessions::{Session, State, documents};
use crate::{network, serve, terminals};

/// A device as it reaches the host: the client a local program uses, with
/// the device's own token in place of the host's.
fn as_device(scratch: &Scratch, token: &str) -> LocalHost {
    let reached = local::read(&scratch.state()).unwrap().expect("the host wrote its file");
    Reached { token: token.to_string(), ..reached }.host().unwrap()
}

/// Press one of the remote-control card's two buttons, and pair a phone
/// with the code it opens: the phone, as it reaches the host.
fn a_phone_paired_as(scratch: &Scratch, host: &Host, grant: &str, name: &str) -> LocalHost {
    scratch.call("pair_device", json!({ "open": "yes", "as": grant })).unwrap();
    host.look();
    let shown = host.server().invite.expect("a code is open");
    assert_eq!(shown.grant.map(Grant::word), Some(grant), "the code carries what the button said");
    let paired = dry_client::pair(&Invite::read(&shown.link).unwrap(), name).unwrap();
    // (The host looks again by itself, a moment later: the card is read as it is after that.)
    host.look();
    as_device(scratch, &paired.token)
}

fn keys(typed: &str) -> Value {
    json!({ "bytes": STANDARD.encode(typed) })
}

/// The status of an answer, and when it is a refusal its code and sentence.
fn said(reply: &dry_client::Reply) -> (u16, Option<Code>, String) {
    match serde_json::from_str::<Problem>(&reply.body) {
        Ok(problem) if reply.status != 200 => (reply.status, Some(problem.code), problem.error),
        _ => (reply.status, None, String::new()),
    }
}

/// The three records of the remote-control cards, as the server's page
/// would be filled now: how many of each, and the words of some.
fn cards(scratch: &Scratch, host: &Host) -> (network::ServerCard, usize, usize) {
    let card = serve::card(Some(host.server()), &scratch.store(), network::wish(&scratch.store()).unwrap());
    let (codes, phones) = (network::remote_code(&card, &LANGUAGES[0]).len(), network::remote_phones(&card, &LANGUAGES[0]).len());
    (card, codes, phones)
}

#[test]
fn a_phone_is_let_in_as_the_card_said_changed_on_the_mac_replaced_by_the_next_and_revoked() {
    let scratch = Scratch::new("remote", 24100);
    network::keep_wish(&scratch.store(), &network::Wish { port: 0, ..network::Wish::default() }).unwrap();
    let host = scratch.host(nobody());
    host.look();
    // A session with a terminal the test holds: no program, so every byte
    // typed into it is one a device sent.
    let session = Session { id: "shell-24101".into(), number: 24101, kind: "shell".into(), mode: Mode::Native, folder: scratch.work(), ran: true, run: None, state: State::Running };
    documents::write(&scratch.store(), &session).unwrap();
    terminals::open("shell-24101", 80, 24);
    terminals::feed("shell-24101", b"$ on the mac\r\n");
    assert_eq!(cards(&scratch, &host).1, 0, "no code is open until a button is pressed");

    // "Watch only": the server is switched on by the press, and the code
    // that is open carries the grant.
    let phone = a_phone_paired_as(&scratch, &host, "watch", "Sam's phone");
    let (card, codes, phones) = cards(&scratch, &host);
    assert_eq!((codes, phones), (0, 1), "the code was used: the phone is the remote control");
    assert_eq!(network::remote_phones(&card, &LANGUAGES[0])[0].words("may").to_string(), "Your remote control: it may watch, and changes nothing.");
    let kept = serve::devices::read(&scratch.store()).unwrap();
    assert_eq!(kept.iter().map(|device| (device.id.as_str(), device.name.as_str(), device.remote, device.grant)).collect::<Vec<_>>(), [("d1", "Sam's phone", true, Some(Grant::Watch))]);

    // It watches: the screen, and nothing that changes anything, with the
    // person's switches off and with all of them on.
    let screen = phone.get("/v1/sessions/shell-24101/screen").unwrap();
    assert!(screen.status == 200 && screen.body.contains("$ on the mac"), "{screen:?}");
    for all_on in [false, true] {
        for switch in ["allow_seeing_sessions", "allow_typing", "allow_opening_sessions", "allow_starting", "allow_answering"] {
            scratch.call(switch, json!({ "answer": if all_on { "yes" } else { "no" } })).unwrap();
        }
        let (status, code, sentence) = said(&phone.post("/v1/sessions/shell-24101/keys", &keys("rm -rf ~\n")).unwrap());
        assert_eq!((status, code), (403, Some(Code::WatchOnly)), "switches on: {all_on}");
        assert_eq!(sentence, "This device was let in to watch only: it types nothing, and sizes, stops and removes no session. On the server's own machine it can be made the remote control.");
        assert_eq!(said(&phone.post("/v1/sessions/shell-24101/size", &json!({ "columns": 40, "lines": 10 })).unwrap()).1, Some(Code::WatchOnly));
        assert_eq!(said(&phone.post("/v1/sessions", &json!({ "kind": "shell" })).unwrap()).1, Some(Code::WatchOnly));
        assert_eq!(said(&phone.post("/v1/instances", &json!({ "engine": "helper" })).unwrap()).1, Some(Code::WatchOnly));
        assert_eq!(phone.get("/v1/sessions").unwrap().status, 200, "switches on: {all_on}");
    }
    assert!(terminals::take_waiting("shell-24101").is_empty(), "nothing a watching phone sent was typed");
    assert_eq!(terminals::wanted("shell-24101"), Some((80, 24)), "nor did it size the person's terminal");

    // On the Mac: "Make it the remote control". Every switch is off again.
    for switch in ["allow_seeing_sessions", "allow_typing", "allow_opening_sessions", "allow_starting", "allow_answering"] {
        scratch.call(switch, json!({ "answer": "no" })).unwrap();
    }
    assert_eq!(scratch.call("grant_device", json!({ "id": "d1", "grant": "control" })), Ok("d1: Sam's phone is asked of its grant alone from now on: it may see and type, as you".to_string()));
    assert_eq!(phone.post("/v1/sessions/shell-24101/keys", &keys("ls\n")).unwrap().status, 200, "the very next key");
    assert_eq!(terminals::take_waiting("shell-24101"), b"ls\n");
    // And back to watching: the very next key is refused.
    scratch.call("grant_device", json!({ "id": "d1", "grant": "watch" })).unwrap();
    assert_eq!(said(&phone.post("/v1/sessions/shell-24101/keys", &keys("ls\n")).unwrap()).1, Some(Code::WatchOnly));
    assert!(terminals::take_waiting("shell-24101").is_empty());

    // A second phone: while its code is only shown, the first one stays,
    // and the card says whom the new one will replace.
    let mut stream = phone.stream("/v1/sessions/shell-24101/output").unwrap();
    scratch.call("pair_device", json!({ "open": "yes", "as": "control" })).unwrap();
    host.look();
    let (card, codes, phones) = cards(&scratch, &host);
    assert_eq!((codes, phones), (1, 1));
    assert_eq!(network::remote_code(&card, &LANGUAGES[0])[0].words("replaces").to_string(), "A new phone replaces Sam's phone: it stops working the moment the new one pairs.");
    assert_eq!(phone.get("/v1/sessions").unwrap().status, 200, "a code only shown replaces nobody");
    let shown = host.server().invite.unwrap();
    let second = dry_client::pair(&Invite::read(&shown.link).unwrap(), "new phone").unwrap();
    let second = as_device(&scratch, &second.token);

    // The moment it paired: the first phone's token is nobody's, and its
    // open stream ends (the list changed, the host looked, the server's
    // streams looked again).
    let refused = said(&phone.get("/v1/sessions").unwrap());
    assert_eq!((refused.0, refused.1), (401, Some(Code::NotPaired)));
    assert_eq!(phone.post("/v1/sessions/shell-24101/keys", &keys("ls\n")).unwrap().status, 401);
    let mut rest = String::new();
    stream.read_to_string(&mut rest).expect("the stream ends, and reads to its end");
    assert!(rest.ends_with("event: bye\ndata: {\"error\":\"This device was removed on the server.\",\"code\":\"not_paired\"}\n\n"), "{rest}");
    let kept = serve::devices::read(&scratch.store()).unwrap();
    assert_eq!(kept.iter().map(|device| (device.id.as_str(), device.name.as_str(), device.grant)).collect::<Vec<_>>(), [("d2", "new phone", Some(Grant::Control))], "one remote control");
    assert_eq!(second.post("/v1/sessions/shell-24101/keys", &keys("pwd\n")).unwrap().status, 200);
    assert_eq!(terminals::take_waiting("shell-24101"), b"pwd\n");

    // Revoked on the Mac: gone at its next request.
    assert_eq!(scratch.call("forget_device", json!({ "id": "d2" })), Ok("d2: removed; it can no longer reach this server".to_string()));
    assert_eq!(second.get("/v1/sessions").unwrap().status, 401);
    assert_eq!(cards(&scratch, &host).2, 0);

    terminals::close("shell-24101");
    host.stop();
}

#[test]
fn an_ordinary_device_follows_the_switches_beside_a_remote_control_and_is_never_replaced_by_one() {
    let scratch = Scratch::new("remote-beside", 24200);
    network::keep_wish(&scratch.store(), &network::Wish { port: 0, ..network::Wish::default() }).unwrap();
    let host = scratch.host(nobody());
    host.look();
    let session = Session { id: "shell-24201".into(), number: 24201, kind: "shell".into(), mode: Mode::Native, folder: scratch.work(), ran: true, run: None, state: State::Running };
    documents::write(&scratch.store(), &session).unwrap();
    terminals::open("shell-24201", 80, 24);

    // "Pair a device", as it always was: no grant, and no `as`.
    scratch.call("pair_device", json!({ "open": "yes" })).unwrap();
    host.look();
    let shown = host.server().invite.expect("an ordinary code is open");
    assert_eq!(shown.grant, None);
    let laptop = dry_client::pair(&Invite::read(&shown.link).unwrap(), "laptop").unwrap();
    let laptop = as_device(&scratch, &laptop.token);
    // Then two remote controls, one after the other.
    a_phone_paired_as(&scratch, &host, "watch", "first phone");
    let phone = a_phone_paired_as(&scratch, &host, "control", "second phone");
    let kept = serve::devices::read(&scratch.store()).unwrap();
    assert_eq!(kept.iter().map(|device| (device.id.as_str(), device.remote, device.grant)).collect::<Vec<_>>(), [("d1", false, None), ("d3", true, Some(Grant::Control))]);

    // The laptop is asked of the switches, each as before: off, then on.
    assert_eq!(said(&laptop.get("/v1/sessions").unwrap()).1, Some(Code::SeeingOff));
    assert_eq!(said(&laptop.post("/v1/sessions/shell-24201/keys", &keys("ls\n")).unwrap()).1, Some(Code::TypingOff));
    scratch.call("allow_typing", json!({ "answer": "yes" })).unwrap();
    assert_eq!(laptop.post("/v1/sessions/shell-24201/keys", &keys("a")).unwrap().status, 200);
    assert_eq!(said(&laptop.get("/v1/sessions").unwrap()).1, Some(Code::SeeingOff), "one switch moves one thing");
    scratch.call("allow_typing", json!({ "answer": "no" })).unwrap();
    // The remote control beside it is asked of none of them.
    assert_eq!(phone.get("/v1/sessions").unwrap().status, 200);
    assert_eq!(phone.post("/v1/sessions/shell-24201/keys", &keys("b")).unwrap().status, 200);
    assert_eq!(terminals::take_waiting("shell-24201"), b"ab");

    terminals::close("shell-24201");
    host.stop();
}
