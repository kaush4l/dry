//! The host as a program on its own machine reaches it: the file it
//! writes, the token in it, and the quit only that token may ask for.
//!
//! ```text
//!   host.look() ──► its server listens on 127.0.0.1 ──► state/host.json, mode 600
//!   LocalHost (from the file) ── real TLS to 127.0.0.1 ──► hello: "local": true
//!                                                      └─► quit ──► a word to whoever started the host
//!   host.stop() ──► the file is gone
//! ```
//!
//! The requests are real: each goes over TLS to the server the host holds,
//! with the client a command line uses (`dry_client::LocalHost`). What the
//! server makes of a request's parts one by one (its peer address, its
//! `Host`, an `Origin`) is tested in the server's own crate.

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use dry_client::Greeted;
use dry_core::remote::Invite;

use super::super::local::{self, FILE, Reached};
use super::{Scratch, nobody};
use crate::{network, tools};

/// What a host says no to a quit that is not local.
const REFUSED: &str = "Only a program on the server's own machine, run by the user who runs the server, may ask this: it sends the token from the host's own file.";

/// The host's file of this state, which is there.
fn written(scratch: &Scratch) -> Reached {
    local::read(&scratch.state()).unwrap().expect("the host wrote its file")
}

/// What a host named `dry` answers a hello.
fn greeted(local: bool) -> Result<Greeted, String> {
    Ok(Greeted { name: "dry".into(), local })
}

/// Every file under `folder`, but the host's own.
fn other_files(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            other_files(&path, found);
        } else if path.file_name().is_some_and(|name| name != FILE) {
            found.push(path);
        }
    }
}

#[test]
fn the_hosts_file_holds_the_port_it_really_listens_on_and_a_token_and_is_gone_after_a_clean_stop() {
    let scratch = Scratch::new("file", 7800);
    let host = scratch.host(nobody());
    assert_eq!(local::read(&scratch.state()), Ok(None), "nothing runs until the first look, so nothing is said");
    host.look();

    let first = written(&scratch);
    // Only its user may read it (600: read and write for the user, nothing for anyone else).
    let mode = std::fs::metadata(scratch.state().join(FILE)).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert_eq!((first.pid, Some(first.port)), (std::process::id(), host.server().local));
    assert!(first.token.len() == 64 && first.token.chars().all(|letter| letter.is_ascii_hexdigit()), "a token is 64 hex characters");
    // The port is one the server really answers on, holding the key the
    // file pins: a request with the token is local, and needs no pairing.
    assert_eq!(first.host().unwrap().hello(), greeted(true));
    // The token is in that file and in no other the host keeps.
    let mut others = Vec::new();
    other_files(&scratch.state(), &mut others);
    assert!(others.len() >= 3, "{others:?}");
    for file in others {
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).to_string();
        assert!(!text.contains(&first.token), "{} holds the token", file.display());
    }

    // Switched on, the one listener moves: the file says the new port, and
    // the token of this run of the host stays.
    let on = network::Wish { on: true, port: 0, ..network::Wish::default() };
    network::keep_wish(&scratch.store(), &on).unwrap();
    host.look();
    let moved = written(&scratch);
    assert_eq!(host.server().listening, Some(format!("127.0.0.1:{}", moved.port)));
    assert_eq!((&moved.token, &moved.pin, moved.pid), (&first.token, &first.pin, first.pid));
    assert_eq!(moved.host().unwrap().hello(), greeted(true));

    host.stop();
    assert_eq!(local::read(&scratch.state()), Ok(None), "a host that stopped left no file");
    let gone = moved.host().unwrap().hello().unwrap_err();
    assert!(gone.starts_with("Nothing answers at 127.0.0.1:"), "{gone}");
}

#[test]
fn a_stale_host_file_is_replaced_on_start() {
    let scratch = Scratch::new("stale", 7900);
    // A host that ended without stopping (a crash) left its file: a process
    // that is gone, a port nothing answers on, a token of its own.
    let mut ended = std::process::Command::new("true").spawn().unwrap();
    let pid = ended.id();
    ended.wait().unwrap();
    let stale = Reached { pid, port: 9, pin: dry_core::remote::Pin([3; 32]).to_link(), token: "5".repeat(64) };
    local::write(&scratch.state(), &stale).unwrap();
    assert!(!stale.still_there());

    // The folder's lock is free, so a host starts, and takes the file away
    // before anything of its own runs.
    let host = scratch.host(nobody());
    assert_eq!(local::read(&scratch.state()), Ok(None));
    host.look();
    let fresh = written(&scratch);
    assert_eq!(fresh.pid, std::process::id());
    assert!(fresh.still_there());
    assert_ne!((fresh.port, &fresh.pin, &fresh.token), (stale.port, &stale.pin, &stale.token));
    assert_eq!(fresh.host().unwrap().hello(), greeted(true));
    // The token of the host that is gone lets nobody in.
    let with_the_old_token = Reached { token: stale.token.clone(), ..fresh.clone() };
    assert_eq!(with_the_old_token.host().unwrap().hello(), greeted(false));
    host.stop();
}

#[test]
fn each_start_of_a_host_makes_a_new_token_and_the_one_before_lets_nobody_in() {
    let scratch = Scratch::new("tokens", 8000);
    let host = scratch.host(nobody());
    host.look();
    let before = written(&scratch);
    host.stop();

    let (host, asked) = scratch.host_to_stop(nobody());
    host.look();
    let now = written(&scratch);
    assert_ne!(before.token, now.token);
    // The key is the folder's own, kept between runs: its pin stays.
    assert_eq!(before.pin, now.pin);
    let old = Reached { token: before.token, ..now.clone() }.host().unwrap();
    assert_eq!(old.hello(), greeted(false));
    assert_eq!(old.quit(), Err(REFUSED.to_string()));
    assert!(asked.recv_timeout(Duration::from_millis(300)).is_err(), "a quit that was refused reached nobody");
    host.stop();
}

#[test]
fn quit_from_a_paired_device_is_refused_and_from_a_local_program_reaches_whoever_started_the_host() {
    let scratch = Scratch::new("quit", 8100);
    let (host, asked) = scratch.host_to_stop(nobody());
    // Switched on with "Pair a device" open: a device pairs with the code shown.
    let pairing = network::Wish { on: true, port: 0, pairing: Some(tools::seconds_now()), ..network::Wish::default() };
    network::keep_wish(&scratch.store(), &pairing).unwrap();
    host.look();
    let invite = Invite::read(&host.server().invite.expect("a code is open").link).unwrap();
    let paired = dry_client::pair(&invite, "phone").unwrap();
    // (Pairing woke the host, which looked again by itself: nothing to wait for.)
    let reached = written(&scratch);

    // A paired device is let in as a device, and is never local: not even
    // from this very machine, to this machine's own name.
    let device = Reached { token: paired.token, ..reached.clone() }.host().unwrap();
    assert_eq!(device.hello(), greeted(false));
    assert_eq!(device.quit(), Err(REFUSED.to_string()));
    assert!(asked.recv_timeout(Duration::from_millis(300)).is_err(), "the device's quit reached nobody");
    assert!(host.server().local.is_some(), "and the host goes on");

    // The host's own token: the word reaches whoever started the host, who
    // stops it. The host does not stop by itself.
    assert_eq!(reached.host().unwrap().quit(), Ok("The host stops.".to_string()));
    asked.recv_timeout(Duration::from_secs(10)).expect("whoever started the host is told to stop it");
    assert_eq!(reached.host().unwrap().hello(), greeted(true), "until it is stopped, it answers");
    host.stop();
    assert_eq!(local::read(&scratch.state()), Ok(None));
}
