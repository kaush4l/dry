//! The client against a real server, started in this test process on
//! `127.0.0.1` with a port the system picks: pairing both ways, a wrong
//! key, and a `Remote` that mirrors, acts, is removed, loses the server
//! and finds it again.
//!
//! The server's one instance, `i1`, asks whether `shell` may run `ls`, as
//! the call `call-1` (`fixture::asking`). Its run never moves; an action it
//! takes only grows its version.

use dry_client::{Greeted, KEY_DIFFERS, LocalHost, SavedPairing, Remote, look, pair, pair_typed};
use dry_core::engine::Seen;
use dry_core::engine::wire::Growing;
use dry_core::instances::fixture::{Still, asking};
use dry_core::instances::{Action, Doing, Drawn, Instances, Link};
use dry_core::remote::{Code, Invite};
use dry_server::{Devices, Fixed, Identity, Local, MemoryDevices, Listening, Owner, Setup, start};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A server and what it was started with, so a test can look inside it,
/// or start it again the same way.
struct Served {
    running: Listening,
    identity: Identity,
    still: Arc<Still>,
    devices: Arc<MemoryDevices>,
}

/// A new server on a free port, with the fixture instance and no devices.
fn served() -> Served {
    let identity = Identity::make(&[]).unwrap();
    let still = Arc::new(Still::new(vec![asking()]));
    let devices = Arc::new(MemoryDevices::new());
    let running = serve(0, &identity, &still, &devices);
    Served { running, identity, still, devices }
}

/// Start a server on this port with these parts.
fn serve(port: u16, identity: &Identity, still: &Arc<Still>, devices: &Arc<MemoryDevices>) -> Listening {
    let setup = Setup { listen: IpAddr::V4(Ipv4Addr::LOCALHOST), port, name: "Studio Mac".into(), identity: identity.clone(), local: None, web: None };
    start(setup, still.clone(), devices.clone(), Arc::new(Fixed { may_start: false })).unwrap()
}

/// The time now, in seconds since 1970, as the server's codes count it.
fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

/// Wait until `done` is true, looking every 50 ms, for at most 10 s.
fn within(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(10), "waited 10 s for: {what}");
        thread::sleep(Duration::from_millis(50));
    }
}

/// Pair with the server by its invite, as a phone named `phone`.
fn paired(served: &Served) -> SavedPairing {
    let invite = served.running.open_code(now()).unwrap();
    pair(&invite, "phone").unwrap()
}

fn to(served: &Served) -> String {
    format!("127.0.0.1:{}", served.running.port)
}

#[test]
fn pairing_with_an_invite_gives_a_token() {
    let served = served();
    let kept = paired(&served);
    assert_eq!(kept.token.len(), 64);
    assert_eq!(kept.name, "Studio Mac");
    assert_eq!(kept.pin, served.running.pin.to_link());
    assert_eq!(served.devices.list().len(), 1);
    served.running.stop();
}

#[test]
fn a_wrong_pin_refuses_to_connect() {
    let served = served();
    let invite = served.running.open_code(now()).unwrap();
    let other = Identity::make(&[]).unwrap().pin().unwrap();
    let wrong = Invite { pin: other, ..invite.clone() };
    assert_eq!(pair(&wrong, "phone"), Err(KEY_DIFFERS.to_string()));
    assert!(KEY_DIFFERS.starts_with("This is not the server you paired with: its key differs."));
    // Nothing was sent: the code is still open, and no device was added.
    assert_eq!(served.running.invite(now()), Some(invite));
    assert!(served.devices.list().is_empty());
    served.running.stop();
}

#[test]
fn the_typed_path_learns_the_pin_the_server_reports() {
    let served = served();
    let seen = look("127.0.0.1", served.running.port).unwrap();
    assert_eq!(seen.pin, served.running.pin);
    assert_eq!(seen.check(), served.running.pin.short());
    assert_eq!(seen.name, "Studio Mac");
    let code = served.running.open_code(now()).unwrap().code;
    let kept = pair_typed(&seen.confirmed(), &code, "phone").unwrap();
    assert_eq!(kept.pin, served.running.pin.to_link());
    served.running.stop();
}

/// An owner that counts how often it was asked to stop its host.
#[derive(Default)]
struct Stopping {
    asked: AtomicUsize,
}

impl Owner for Stopping {
    fn may_start(&self) -> bool {
        false
    }

    fn code_changed(&self) {}

    fn quit(&self) {
        self.asked.fetch_add(1, Ordering::SeqCst);
    }
}

/// Over real TLS on 127.0.0.1: the token of the host's own file makes a
/// program local; another token, and a paired device's, do not; and the
/// token is never sent to a server holding another key.
#[test]
fn a_program_on_this_machine_is_local_with_the_hosts_token_and_only_it_stops_the_host() {
    let identity = Identity::make(&[]).unwrap();
    let (token, local) = Local::make().unwrap();
    let owner = Arc::new(Stopping::default());
    let setup = Setup { listen: IpAddr::V4(Ipv4Addr::LOCALHOST), port: 0, name: "Studio Mac".into(), identity, local: Some(local), web: None };
    let running = start(setup, Arc::new(Still::new(vec![asking()])), Arc::new(MemoryDevices::new()), owner.clone()).unwrap();
    let host = LocalHost { port: running.port, pin: running.pin, token };
    let asked = || owner.asked.load(Ordering::SeqCst);
    let not_local = Greeted { name: "Studio Mac".into(), local: false };
    let refused = "Only a program on the server's own machine, run by the user who runs the server, may ask this: it sends the token from the host's own file.";

    assert_eq!(host.hello(), Ok(Greeted { name: "Studio Mac".into(), local: true }));
    // A token of another run of the host, and none at all.
    let another = LocalHost { token: "0".repeat(64), ..host.clone() };
    assert_eq!(another.hello(), Ok(not_local.clone()));
    assert_eq!(another.quit(), Err(refused.to_string()));
    let none = LocalHost { token: String::new(), ..host.clone() };
    assert_eq!((none.hello(), none.quit()), (Ok(not_local.clone()), Err(refused.to_string())));
    // A paired device is let in as a device, and is never local.
    let paired = pair(&running.open_code(now()).unwrap(), "phone").unwrap();
    let device = LocalHost { token: paired.token, ..host.clone() };
    assert_eq!((device.hello(), device.quit()), (Ok(not_local), Err(refused.to_string())));
    // Another key at that port: refused before anything is sent.
    let other_key = LocalHost { pin: Identity::make(&[]).unwrap().pin().unwrap(), ..host.clone() };
    assert_eq!((other_key.hello(), other_key.quit()), (Err(KEY_DIFFERS.to_string()), Err(KEY_DIFFERS.to_string())));
    assert_eq!(asked(), 0, "nobody refused reached the owner");
    // Nothing of the token is printed with it.
    assert!(!format!("{host:?}").contains(&host.token));

    assert_eq!(host.quit(), Ok("The host stops.".to_string()));
    within("the owner was told to stop its host", || asked() == 1);
    running.stop();
    let gone = host.hello().unwrap_err();
    assert!(gone.starts_with("Nothing answers at 127.0.0.1:"), "{gone}");
}

#[test]
fn a_wrong_code_is_the_servers_own_sentence() {
    let served = served();
    let invite = served.running.open_code(now()).unwrap();
    let wrong = Invite { code: "ZZZZZZ".into(), ..invite };
    assert_eq!(pair(&wrong, "phone"), Err("That is not the code the server shows.".to_string()));
    served.running.stop();
}

#[test]
fn a_remote_mirrors_the_server_and_its_actions_reach_it() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || remote.status().link == Link::Live { to: to(&served) });
    let listed = remote.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, "i1");
    assert_eq!(listed[0].doing, Doing::Asking);
    assert_eq!(remote.open("i1").map(|shown| shown.run), Some(asking().run));

    // What its run drew is asked for by itself: first which there are, then each.
    let drawn: Vec<Drawn> = remote.line().read("/v1/instances/i1/pictures").unwrap();
    assert_eq!((drawn.len(), drawn[0].name.as_str(), drawn[0].bytes.is_empty()), (1, "look-1.png", true));
    let whole: Drawn = remote.line().read("/v1/instances/i1/pictures/k1").unwrap();
    assert_eq!(whole.bytes, [0x89, b'P', b'N', b'G', 0xFF]);
    assert_eq!(remote.line().read::<Drawn>("/v1/instances/i1/pictures/k9").map_err(|problem| problem.error), Err("That picture is not there.".to_string()));

    let seen: Seen = remote.line().read("/v1/instances/i1/artifacts").unwrap();
    assert_eq!(seen.artifacts[0].name, "plan");

    let before = remote.version();
    let allow = Action::Allow { id: "i1".into(), call: "call-1".into(), yes: true };
    assert_eq!(remote.act(allow.clone()), Ok("Sent.".to_string()));
    within("the server took the yes", || served.still.acted() == [allow.clone()]);
    within("the mirror's version grew", || remote.version() > before);
    within("the instance's new version arrived", || remote.open("i1").map(|shown| shown.instance.version) == Some(2));
    remote.stop();
    served.running.stop();
}

#[test]
fn a_far_instance_is_tried_again_on_its_server() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || remote.status().link == Link::Live { to: to(&served) });
    let again = Action::Again { id: "i1".into() };
    assert_eq!(remote.act(again.clone()), Ok("Sent.".to_string()));
    within("the server took the try again", || served.still.acted() == [again.clone()]);
    remote.stop();
    served.running.stop();
}

#[test]
fn a_remote_given_a_channel_is_told_of_each_change_and_closes_it_when_stopped() {
    let served = served();
    let (changed, told) = channel();
    let remote = Remote::start_telling(paired(&served), changed).unwrap();
    // The server's hello is the first change.
    assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(()));
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    while told.try_recv().is_ok() {}

    let allow = Action::Allow { id: "i1".into(), call: "call-1".into(), yes: true };
    assert_eq!(remote.act(allow), Ok("Sent.".to_string()));
    // The server's answer to the yes is the instance with its new version.
    assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(()));
    within("the instance's new version arrived", || remote.open("i1").map(|shown| shown.instance.version) == Some(2));

    remote.stop();
    // Every sender went with the stopped `Remote`: the channel is closed.
    while told.try_recv().is_ok() {}
    assert!(told.recv_timeout(Duration::from_secs(2)).is_err());
    served.running.stop();
}

/// The words go over the real connection as they grow, and end there too.
/// The window is not told on the channel: it would read everything again.
#[test]
fn a_remote_sees_an_answer_grow_and_end() {
    let served = served();
    let (changed, told) = channel();
    let remote = Remote::start_telling(paired(&served), changed).unwrap();
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    while told.try_recv().is_ok() {}
    let version = remote.version();
    for words in ["So", "So far"] {
        let growing = Growing { words: words.into(), ..Growing::default() };
        served.still.write("i1", Some(growing.clone()));
        within(words, || remote.growing().get("i1") == Some(&growing));
        assert_eq!(remote.open("i1").and_then(|shown| shown.growing), Some(growing));
    }
    served.still.write("i1", None);
    within("the answer is over", || remote.growing().is_empty());
    assert_eq!(remote.version(), version);
    assert!(told.try_recv().is_err());
    remote.stop();
    served.running.stop();
}

#[test]
fn a_stale_yes_lands_as_a_note() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    let stale = Action::Allow { id: "i1".into(), call: "call-9".into(), yes: true };
    assert_eq!(remote.act(stale), Ok("Sent.".to_string()));
    within("the refusal is a note", || remote.status().notes.contains(&"That question is no longer the one waiting.".to_string()));
    remote.stop();
    served.running.stop();
}

#[test]
fn an_id_that_cannot_be_one_is_refused_before_sending() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    assert!(remote.act(Action::Stop { id: "../pair".into() }).is_err());
    remote.stop();
    assert!(served.still.acted().is_empty());
    served.running.stop();
}

#[test]
fn forgetting_the_device_on_the_server_removes_the_link() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    served.devices.forget("d1").unwrap();
    within("the link is removed", || remote.status().link == Link::Removed { to: to(&served) });
    remote.stop();
    served.running.stop();
}

#[test]
fn a_stopped_server_is_lost_and_found_again_without_pairing() {
    let served = served();
    let port = served.running.port;
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    served.running.stop();
    within("the link is lost", || matches!(remote.status().link, Link::Lost { .. }));
    let again = serve(port, &served.identity, &served.still, &served.devices);
    within("the link is live again", || matches!(remote.status().link, Link::Live { .. }));
    assert_eq!(remote.list().len(), 1);
    remote.stop();
    again.stop();
}

#[test]
fn pair_typed_needs_a_confirmed_look() {
    // `pair_typed` takes only a `Confirmed`, which only `Looked::confirmed`
    // makes: the person's "they match" is a step the app must write.
    let served = served();
    let seen = look("127.0.0.1", served.running.port).unwrap();
    let confirmed = seen.clone().confirmed();
    let code = served.running.open_code(now()).unwrap().code;
    assert!(pair_typed(&confirmed, &code, "phone").is_ok());
    assert_eq!(served.devices.list().len(), 1);
    served.running.stop();
}

#[test]
fn act_after_removed_is_refused_not_sent() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    served.devices.forget("d1").unwrap();
    within("the link is removed", || matches!(remote.status().link, Link::Removed { .. }));
    let refused = remote.act(Action::Stop { id: "i1".into() }).unwrap_err();
    assert_eq!(refused.code, Code::NotPaired);
    assert!(remote.list().is_empty());
    remote.stop();
    assert!(served.still.acted().is_empty());
    served.running.stop();
}

#[test]
fn an_action_to_a_stopped_server_says_maybe_not_sent() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    served.running.stop();
    within("the link is lost", || matches!(remote.status().link, Link::Lost { .. }));
    assert_eq!(remote.act(Action::Stop { id: "i1".into() }), Ok("Sent.".to_string()));
    within("the note says it may not have been sent", || remote.status().notes.iter().any(|note| note.starts_with("Maybe not sent: ")));
    remote.stop();
}

#[test]
fn stopping_a_remote_ends_its_threads_at_once() {
    let served = served();
    let remote = Remote::start(paired(&served)).unwrap();
    within("the link is live", || matches!(remote.status().link, Link::Live { .. }));
    let started = Instant::now();
    remote.stop();
    assert!(started.elapsed() < Duration::from_secs(2), "stop took {:?}", started.elapsed());
    served.running.stop();
}
