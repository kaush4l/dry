//! The stream of changes (`GET /v1/events`): how a client hears what the
//! Mac's instances do, without asking again and again.
//!
//! ```text
//!   connect ──► retry + hello (every instance, whole; every session, as a card)
//!                 │
//!                 ▼
//!   every 250 ms, and at once when the host looked:
//!                 next(watch) ──► `instance` for each one whose version grew
//!                 ▲               `growing`  for each one whose model wrote more, or is done
//!                 │               `gone`     for each one no longer listed
//!                 │               `session`  for each session that is new, or whose card changed
//!                 │               `session_gone` for each one no longer listed
//!                 │               `mission`  for each mission that is new, or whose record changed
//!                 │               `mission_gone` for each one that was forgotten
//!                 │               `hello`    again, whole, when a switch of the person's changed
//!                 │               `bye`      when the device was removed; the stream ends
//!                 └── watch ◄──── `: ping`   after 15 s of quiet
//! ```
//!
//! `next` decides and does nothing: it is given the watch (what this
//! client was sent so far), whether its device is still paired, the
//! instances, and the sessions as this client may see them (`Terminals`),
//! and gives back what to send and the watch after it. The `stream` below
//! only waits, calls `next`, and hands the text to actix.
//!
//! The wait is for the clock, 250 ms, or for the host to have looked at
//! its documents (`Shared::looked`), whichever is first: so what a look
//! changed (a session started, a switch moved) is sent at once, and what
//! changes with no look (a growing answer, a terminal's title) at the next
//! tick. A session's card is sent when anything in it changed but its
//! `version`, which grows with every byte its program writes: that is what
//! the session's own stream is for (`output.rs`).
//!
//! What a device is told is what that device may do (`grants.rs`): the
//! `hello` says whether it may start instances and what it may do with the
//! sessions, by its own grant when the person gave it one, by the person's
//! switches otherwise. The device is read again from the list at every
//! tick, by the hash of its token: one removed, or replaced by a new
//! remote control, gets `bye`; one whose grant was changed on the server's
//! own machine gets a whole new `hello`, as when a switch moves.
//!
//! A local program (`guard::Caller::Local`) may follow the stream too: it
//! is no device, so nothing is looked up for it, it sees every session, and
//! it is told whole paths.
//! A growing answer is sent by itself, not with its run, as it changes at
//! nearly every tick. It is sent whole each time: the host keeps it short
//! (the app: its last 32 KB), far below what a client's reader takes.
//!
//! There are no channels and no log of events: a client that connects
//! again gets a new `hello` with everything, so it cannot miss anything.
//!
//! (Java: like a Spring `SseEmitter` fed by a timer, except that actix
//! pulls: each time it can send more, it asks the stream for its next
//! chunk, and the stream sleeps, looks, and gives one.)

use crate::devices::Device;
use crate::guard::Caller;
use crate::missions::name_of;
use crate::shared::Shared;
use actix_web::rt::time::sleep;
use actix_web::web::{Bytes, Data};
use dry_core::engine::wire::Growing;
use dry_core::instances::Instances;
use dry_core::remote::{Code, Event, Gone, Growth, May, PING, PROTOCOL, Problem, RETRY, SessionCard, Welcome, frame};
use futures_util::Stream;
use futures_util::future::select;
use futures_util::stream::unfold;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::pin::pin;
use std::time::Duration;

/// How often a stream looks for changes.
pub const TICK: Duration = Duration::from_millis(250);

/// How many quiet ticks make a ping: 60 × 250 ms = 15 s.
pub const QUIET_TICKS: u32 = 60;

/// Every how many ticks the missions are looked at: 4 × 250 ms = 1 s.
const MISSIONS_EVERY: u32 = 4;

/// What one client's stream has sent so far. Plain data.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Watch {
    /// The hash of the device's token, looked up every tick: a removed
    /// device is cut off within one tick.
    pub hash: String,
    /// The server's name, for a new `hello`.
    pub name: String,
    /// Whether a device may start instances, as the last `hello` said.
    pub may_start: bool,
    /// The client is a program on the server's own machine, not a device:
    /// there is no pairing to look up, and no switch to ask.
    #[serde(default)]
    pub local: bool,
    /// What the client may do with the sessions, as the last `hello` said.
    #[serde(default)]
    pub may: May,
    /// Each session sent, by id, as its card was.
    #[serde(default)]
    pub sessions: BTreeMap<String, SessionCard>,
    /// Each mission sent, by name, as it was. (A `hello` says none: they come at the next look.)
    #[serde(default)]
    pub missions: BTreeMap<String, Value>,
    /// Each instance sent, by id, with the version it had.
    pub sent: BTreeMap<String, u64>,
    /// The growing answer last sent of each instance that has one, by id.
    #[serde(default)]
    pub growing: BTreeMap<String, Growing>,
    /// The whole set's version when it was last looked at.
    pub seen_version: u64,
    /// Ticks since anything was sent.
    pub quiet: u32,
    /// `bye` was sent; the stream ends.
    pub ended: bool,
}

/// What one tick sends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub events: Vec<Event>,
    /// Nothing was sent for 15 s: send a ping, so the client knows the
    /// connection lives.
    pub ping: bool,
}

/// The server's sessions as one client may see them now: what it may do
/// with them, and their cards (none while it may not see them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Terminals {
    pub may: May,
    pub cards: Vec<SessionCard>,
    /// The missions, none for who may not see the sessions; `None`: not looked at now.
    pub missions: Option<Vec<Value>>,
}

/// What a local program may do with the sessions: all of it.
const ALL: May = May { see_sessions: true, type_into_sessions: true, open_sessions: true };

impl Terminals {
    /// The sessions as a client that may do `may` with them sees them,
    /// asked of the app now: their cards while it may see them, and none
    /// otherwise. `local`: a program on this machine, told whole paths.
    pub fn seen_as(shared: &Shared, may: May, local: bool) -> Terminals {
        let cards = if may.see_sessions { shared.sessions.list(local) } else { Vec::new() };
        Terminals { may, cards, missions: None }
    }
}

/// What one client is told now: whether it may start instances, and the
/// sessions as it may see them. A local program is the person: it sees
/// every session, and is told how the start switch stands. A device is
/// told what that device may do, by its grant or by the switches
/// (`Shared::allowed`); `device` is the device as the list has it now,
/// `None` once it was removed, and then nothing is told.
fn told(shared: &Shared, device: Option<&Device>, local: bool) -> (bool, Terminals) {
    if local {
        return (shared.may_start(), Terminals::seen_as(shared, ALL, true));
    }
    match device {
        Some(device) => {
            let allowed = shared.allowed(device);
            (allowed.start_instances, Terminals::seen_as(shared, allowed.sessions(), false))
        }
        None => (false, Terminals::default()),
    }
}

/// The first event of a stream, with everything in it, and the watch that
/// remembers what it sent. (A watch made here is a device's: `stream`
/// marks a local program's.)
pub fn hello(hash: &str, name: &str, may_start: bool, instances: &dyn Instances, terminals: &Terminals) -> (Event, Watch) {
    // The version is read before the list, so a change made in between
    // is seen again on the next tick rather than missed.
    let seen_version = instances.version();
    let mut sent = BTreeMap::new();
    let mut growing = BTreeMap::new();
    let mut shown = Vec::new();
    for summary in instances.list() {
        if let Some(one) = instances.open(&summary.id) {
            sent.insert(one.instance.id.clone(), one.instance.version);
            if let Some(answer) = &one.growing {
                growing.insert(one.instance.id.clone(), answer.clone());
            }
            shown.push(one);
        }
    }
    let sessions = terminals.cards.iter().map(|card| (card.id.clone(), card.clone())).collect();
    let welcome = Welcome { protocol: PROTOCOL, name: name.to_string(), may_start, instances: shown, sessions: terminals.cards.clone(), may: terminals.may };
    let watch = Watch { hash: hash.to_string(), name: name.to_string(), may_start, local: false, may: terminals.may, sessions, missions: BTreeMap::new(), sent, growing, seen_version, quiet: 0, ended: false };
    (Event::Hello(welcome), watch)
}

/// One tick: what to send now, and the watch after it. `may_start` is the
/// server's start switch now, and `terminals.may` the switches for the
/// sessions: when any changed, the client gets a whole new `hello`, which
/// it takes in place of everything it had.
pub fn next(watch: &Watch, still_paired: bool, may_start: bool, instances: &dyn Instances, terminals: &Terminals) -> (Tick, Watch) {
    let mut after = watch.clone();
    if !still_paired {
        after.ended = true;
        let bye = Problem::new(Code::NotPaired, "This device was removed on the server.");
        return (Tick { events: vec![Event::Bye(bye)], ping: false }, after);
    }
    if may_start != watch.may_start || terminals.may != watch.may {
        let (hello, fresh) = hello(&watch.hash, &watch.name, may_start, instances, terminals);
        return (Tick { events: vec![hello], ping: false }, Watch { local: watch.local, ..fresh });
    }
    let version = instances.version();
    let mut events = if version == watch.seen_version { Vec::new() } else { changes(&mut after, instances) };
    events.extend(grown(&mut after, instances.growing()));
    events.extend(sessions_changed(&mut after, &terminals.cards));
    if let Some(missions) = &terminals.missions {
        events.extend(missions_changed(&mut after, missions));
    }
    after.seen_version = version;
    if !events.is_empty() {
        after.quiet = 0;
        return (Tick { events, ping: false }, after);
    }
    after.quiet += 1;
    if after.quiet < QUIET_TICKS {
        return (Tick::default(), after);
    }
    after.quiet = 0;
    (Tick { events: Vec::new(), ping: true }, after)
}

/// The events for what changed since the watch was written, noting each
/// in the watch: an `instance` for each new or grown one, a `gone` for
/// each one no longer listed.
fn changes(watch: &mut Watch, instances: &dyn Instances) -> Vec<Event> {
    let mut events = Vec::new();
    let mut listed = BTreeMap::new();
    for summary in instances.list() {
        listed.insert(summary.id.clone(), summary.version);
        if watch.sent.get(&summary.id) == Some(&summary.version) {
            continue;
        }
        // An instance removed between `list` and `open` is caught as gone
        // on a later tick.
        if let Some(one) = instances.open(&summary.id) {
            watch.sent.insert(summary.id.clone(), one.instance.version);
            // What is sent whole takes the growing answer with it, or ends it.
            watch.growing.remove(&summary.id);
            if let Some(answer) = &one.growing {
                watch.growing.insert(summary.id.clone(), answer.clone());
            }
            events.push(Event::Instance(one));
        }
    }
    let gone: Vec<String> = watch.sent.keys().filter(|id| !listed.contains_key(*id)).cloned().collect();
    for id in gone {
        watch.sent.remove(&id);
        watch.growing.remove(&id);
        events.push(Event::Gone(Gone { id }));
    }
    events
}

/// The events for the answers being written `now`: one for each that is not
/// as it was last sent, and one saying it is over for each that is gone.
/// Only instances the client was sent count. The watch notes what is sent.
fn grown(watch: &mut Watch, now: BTreeMap<String, Growing>) -> Vec<Event> {
    let mut events = Vec::new();
    let over: Vec<String> = watch.growing.keys().filter(|id| !now.contains_key(*id)).cloned().collect();
    for id in over {
        watch.growing.remove(&id);
        events.push(Event::Growing(Growth { id, growing: None }));
    }
    for (id, answer) in now {
        if !watch.sent.contains_key(&id) || watch.growing.get(&id) == Some(&answer) {
            continue;
        }
        watch.growing.insert(id.clone(), answer.clone());
        events.push(Event::Growing(Growth { id, growing: Some(answer) }));
    }
    events
}

/// The events for the sessions as they are `now`: a `session` for each
/// that is new or whose card is not as it was sent, and a `session_gone`
/// for each sent that is listed no longer. The watch notes what is sent.
fn sessions_changed(watch: &mut Watch, now: &[SessionCard]) -> Vec<Event> {
    let mut events = Vec::new();
    let gone: Vec<String> = watch.sessions.keys().filter(|id| !now.iter().any(|card| card.id == **id)).cloned().collect();
    for id in gone {
        watch.sessions.remove(&id);
        events.push(Event::SessionGone(Gone { id }));
    }
    for card in now {
        if watch.sessions.get(&card.id).is_some_and(|sent| same_but_version(sent, card)) {
            continue;
        }
        watch.sessions.insert(card.id.clone(), card.clone());
        events.push(Event::Session(card.clone()));
    }
    events
}

/// The events for the missions as they are `now`: one for each that is not as it was sent, and one for each forgotten.
fn missions_changed(watch: &mut Watch, now: &[Value]) -> Vec<Event> {
    let mut events = Vec::new();
    let gone: Vec<String> = watch.missions.keys().filter(|name| !now.iter().any(|mission| name_of(mission) == **name)).cloned().collect();
    for name in gone {
        watch.missions.remove(&name);
        events.push(Event::MissionGone(Gone { id: name }));
    }
    for mission in now {
        if watch.missions.get(name_of(mission)) != Some(mission) {
            watch.missions.insert(name_of(mission).to_string(), mission.clone());
            events.push(Event::Mission(mission.clone()));
        }
    }
    events
}

/// Whether two cards of one session say the same, the count of what its
/// screen showed aside: that grows with every byte its program writes.
fn same_but_version(sent: &SessionCard, now: &SessionCard) -> bool {
    // (`..now.clone()`: every other field as `now` has it.)
    *sent == SessionCard { version: sent.version, ..now.clone() }
}

/// The text one tick puts on the stream: its events, or a ping, or nothing.
pub fn text(tick: &Tick) -> String {
    let mut text = String::new();
    for event in &tick.events {
        text.push_str(&frame(event));
    }
    if tick.ping {
        text.push_str(PING);
    }
    text
}

/// What the stream carries from one chunk to the next.
struct StreamState {
    shared: Data<Shared>,
    watch: Watch,
    /// The opening text (`retry` and `hello`), until it is sent.
    opening: Option<String>,
    /// Ticks since the missions were looked at: their records are files, read less often than what is held.
    since: u32,
    /// How often the host had looked when this stream last did: a look
    /// since then ends its wait at once.
    looked: u64,
}

/// The stream of changes for one client, a device or a local program, as
/// actix sends it: the opening text, then whatever each tick has to say,
/// until `bye`. A client that goes away simply stops being read; actix
/// then drops the stream.
// (`impl Stream<...>`: some type of stream, which the compiler names; the
// caller only needs to know it gives chunks of bytes.)
pub fn stream(shared: Data<Shared>, caller: Caller) -> impl Stream<Item = Result<Bytes, actix_web::Error>> {
    let (device, local) = match caller {
        Caller::Device(device) => (Some(device), false),
        Caller::Local => (None, true),
    };
    let hash = device.as_ref().map(|device| device.hash.clone()).unwrap_or_default();
    let (may_start, terminals) = told(&shared, device.as_ref(), local);
    let (hello, watch) = hello(&hash, &shared.name, may_start, shared.instances.as_ref(), &terminals);
    let watch = Watch { local, ..watch };
    let opening = format!("{RETRY}{}", frame(&hello));
    // (Read after the hello was made: a look between the two only makes
    // the first tick come at once, and find nothing new.)
    let looked = shared.looked.count();
    let first = StreamState { shared, watch, opening: Some(opening), since: MISSIONS_EVERY, looked };
    // (`unfold`: a stream made by calling `next_chunk` again and again, each
    // time with the state the last call handed back, until it gives `None`.)
    unfold(first, next_chunk)
}

/// The stream's next chunk: wait for a tick that has something to say,
/// and say it.
// (What it gives back: `Some((chunk, state))` means send this chunk, then
// call again with this state; `None` means the stream is over.
// `.await`: pause here without holding the thread, so other requests are
// served meanwhile. The one pause is between ticks: 250 ms, or less when
// the host looked meanwhile.)
async fn next_chunk(mut state: StreamState) -> Option<(Result<Bytes, actix_web::Error>, StreamState)> {
    // (`take`: the opening text, leaving `None` in its place, so it is sent once.)
    if let Some(opening) = state.opening.take() {
        return Some((Ok(Bytes::from(opening)), state));
    }
    loop {
        if state.watch.ended {
            return None;
        }
        // (`select`: whichever comes first; the other wait is let go.
        // `pin!`: keeps each wait in place while both are looked at.)
        select(pin!(sleep(TICK)), pin!(state.shared.looked.told_since(state.looked))).await;
        // Noted before the look, so a look of the host's during it is not missed.
        state.looked = state.shared.looked.count();
        // The device as the list has it now: gone, or with another grant.
        let device = if state.watch.local { None } else { state.shared.devices.find(&state.watch.hash) };
        let still_paired = state.watch.local || device.is_some();
        let (may_start, mut terminals) = told(&state.shared, device.as_ref(), state.watch.local);
        state.since += 1;
        if state.since >= MISSIONS_EVERY {
            state.since = 0;
            terminals.missions = Some(if terminals.may.see_sessions { state.shared.sessions.missions() } else { Vec::new() });
        }
        let (tick, watch) = next(&state.watch, still_paired, may_start, state.shared.instances.as_ref(), &terminals);
        state.watch = watch;
        let text = text(&tick);
        if !text.is_empty() {
            return Some((Ok(Bytes::from(text)), state));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::instances::Action;
    use dry_core::instances::fixture::{Still, asking};
    use dry_core::machine::{Ended, Mode};
    use dry_core::remote::SessionState;

    fn started(still: &Still) -> Watch {
        let (event, watch) = hello("hash", "Studio Mac", false, still, &Terminals::default());
        let Event::Hello(welcome) = event else { panic!("the first event is not hello") };
        assert_eq!(welcome.instances, [asking()]);
        watch
    }

    #[test]
    fn hello_carries_every_instance_and_the_watch_remembers_them() {
        let still = Still::new(vec![asking()]);
        let watch = started(&still);
        assert_eq!(watch.sent.get("i1"), Some(&1));
        assert_eq!(watch.seen_version, 1);
    }

    #[test]
    fn a_mission_is_told_when_its_record_changed_and_when_it_is_forgotten_and_not_between() {
        let still = Still::new(vec![asking()]);
        let looks = |missions: Option<Vec<Value>>| Terminals { missions, ..Terminals::default() };
        let shop = |stands: &str| serde_json::json!({ "name": "shop", "stands": stands });
        let mut watch = started(&still);
        for (now, told) in [
            (Some(vec![shop("at work")]), vec![Event::Mission(shop("at work"))]),
            (Some(vec![shop("at work")]), vec![]),
            (None, vec![]),
            (Some(vec![shop("stopped")]), vec![Event::Mission(shop("stopped"))]),
            (Some(vec![]), vec![Event::MissionGone(Gone { id: "shop".into() })]),
        ] {
            let (tick, after) = next(&watch, true, false, &still, &looks(now));
            assert_eq!(tick.events, told);
            watch = after;
        }
    }

    #[test]
    fn a_quiet_tick_sends_nothing() {
        let still = Still::new(vec![asking()]);
        let (tick, after) = next(&started(&still), true, false, &still, &Terminals::default());
        assert_eq!(tick, Tick::default());
        assert_eq!(after.quiet, 1);
    }

    #[test]
    fn an_instance_whose_version_grew_is_sent_whole_once() {
        let still = Still::new(vec![asking()]);
        let watch = started(&still);
        still.act(Action::Say { id: "i1".into(), words: "hi".into() }).unwrap();
        let (tick, after) = next(&watch, true, false, &still, &Terminals::default());
        let Some(Event::Instance(shown)) = tick.events.first() else { panic!("no instance event: {tick:?}") };
        assert_eq!(shown.instance.version, 2);
        assert_eq!(after.sent.get("i1"), Some(&2));
        let (again, _) = next(&after, true, false, &still, &Terminals::default());
        assert_eq!(again, Tick::default());
    }

    #[test]
    fn a_growing_answer_is_sent_by_itself_once_for_each_change_and_then_its_end() {
        let still = Still::new(vec![asking()]);
        let watch = started(&still);
        let growing = Growing { words: "So far".into(), ..Growing::default() };
        still.write("i1", Some(growing.clone()));
        let (tick, after) = next(&watch, true, false, &still, &Terminals::default());
        assert_eq!(tick.events, [Event::Growing(Growth { id: "i1".into(), growing: Some(growing) })]);
        let (quiet, after) = next(&after, true, false, &still, &Terminals::default());
        assert_eq!(quiet, Tick::default(), "nothing new, nothing sent");
        still.write("i1", None);
        let (tick, after) = next(&after, true, false, &still, &Terminals::default());
        assert_eq!(tick.events, [Event::Growing(Growth { id: "i1".into(), growing: None })]);
        assert!(after.growing.is_empty());
    }

    #[test]
    fn an_instance_sent_whole_carries_its_growing_answer_and_ends_the_last_one() {
        let still = Still::new(vec![asking()]);
        still.write("i1", Some(Growing { words: "So far".into(), ..Growing::default() }));
        let (_, watch) = hello("hash", "Studio Mac", false, &still, &Terminals::default());
        assert_eq!(next(&watch, true, false, &still, &Terminals::default()).0, Tick::default(), "the hello carried it");
        // The whole answer came: a new version, and no growing answer.
        still.write("i1", None);
        still.act(Action::Say { id: "i1".into(), words: "hi".into() }).unwrap();
        let (tick, _) = next(&watch, true, false, &still, &Terminals::default());
        assert!(matches!(tick.events.as_slice(), [Event::Instance(shown)] if shown.growing.is_none()), "{tick:?}");
    }

    #[test]
    fn an_instance_no_longer_listed_is_gone() {
        let still = Still::new(vec![]);
        let mut watch = Watch::default();
        watch.sent.insert("i2".into(), 3);
        let (tick, after) = next(&watch, true, false, &still, &Terminals::default());
        assert_eq!(tick.events, [Event::Gone(Gone { id: "i2".into() })]);
        assert!(after.sent.is_empty());
    }

    #[test]
    fn an_instance_removed_and_added_again_is_sent_again() {
        // Removed, then added again under the same id with a newer version,
        // as `Summary.version` asks of every host.
        let still = Still::new(vec![]);
        let mut watch = Watch::default();
        watch.sent.insert("i1".into(), 0);
        let (tick, mut after) = next(&watch, true, false, &still, &Terminals::default());
        assert_eq!(tick.events, [Event::Gone(Gone { id: "i1".into() })]);
        // A real set's version grows when an instance comes back; two
        // fixtures each start at 1, so the watch is told it saw less.
        after.seen_version = 0;
        let again = Still::new(vec![asking()]);
        let (tick, _) = next(&after, true, false, &again, &Terminals::default());
        assert_eq!(tick.events, [Event::Instance(asking())]);
    }

    #[test]
    fn a_change_to_may_start_reaches_an_open_stream() {
        let still = Still::new(vec![asking()]);
        let (tick, after) = next(&started(&still), true, true, &still, &Terminals::default());
        let [Event::Hello(welcome)] = tick.events.as_slice() else { panic!("no hello: {tick:?}") };
        assert!(welcome.may_start);
        assert_eq!(welcome.instances, [asking()]);
        assert!(after.may_start);
        let (quiet, _) = next(&after, true, true, &still, &Terminals::default());
        assert_eq!(quiet, Tick::default());
    }

    #[test]
    fn a_change_made_between_version_and_list_is_sent_on_the_next_tick() {
        // The watch says it saw the set's version 1 and sent `i1` at 1;
        // meanwhile `i1` moved to 2, and the set's version with it.
        let still = Still::new(vec![asking()]);
        let watch = started(&still);
        still.act(Action::Stop { id: "i1".into() }).unwrap();
        let (tick, after) = next(&watch, true, false, &still, &Terminals::default());
        assert_eq!(tick.events.len(), 1);
        assert_eq!(after.seen_version, 2);
    }

    #[test]
    fn a_removed_device_gets_bye_and_the_stream_ends() {
        let still = Still::new(vec![asking()]);
        let (tick, after) = next(&started(&still), false, false, &still, &Terminals::default());
        let [Event::Bye(problem)] = tick.events.as_slice() else { panic!("no bye: {tick:?}") };
        assert_eq!(problem.code, Code::NotPaired);
        assert!(after.ended);
        assert!(text(&tick).starts_with("event: bye\n"));
    }

    /// What was written since goes with the instances: not to it any more.
    #[test]
    fn a_removed_device_is_not_sent_the_answer_that_grew_meanwhile() {
        let still = Still::new(vec![asking()]);
        let watch = started(&still);
        still.write("i1", Some(Growing { words: "secret".into(), ..Growing::default() }));
        let (tick, after) = next(&watch, false, false, &still, &Terminals::default());
        assert!(matches!(tick.events.as_slice(), [Event::Bye(_)]), "{tick:?}");
        assert!(after.ended && !text(&tick).contains("secret"));
    }

    /// One session's card, as a device is told it.
    fn card(id: &str, state: SessionState, version: u64) -> SessionCard {
        SessionCard { id: id.into(), kind: "shell".into(), mode: Mode::Native, state, folder: "notes".into(), title: String::new(), columns: 80, lines: 24, version }
    }

    const SEEING: May = May { see_sessions: true, type_into_sessions: false, open_sessions: false };

    fn seeing(cards: Vec<SessionCard>) -> Terminals {
        Terminals { may: SEEING, cards, missions: None }
    }

    #[test]
    fn hello_carries_the_sessions_and_what_the_device_may_do_with_them() {
        let still = Still::new(vec![asking()]);
        let terminals = seeing(vec![card("shell-3", SessionState::Running, 5)]);
        let (event, watch) = hello("hash", "Studio Mac", false, &still, &terminals);
        let Event::Hello(welcome) = event else { panic!("the first event is not hello") };
        assert_eq!((welcome.sessions, welcome.may), (terminals.cards.clone(), SEEING));
        assert_eq!(watch.sessions.get("shell-3"), terminals.cards.first());
        // Nothing changed since: nothing is sent.
        assert_eq!(next(&watch, true, false, &still, &terminals).0, Tick::default());
    }

    #[test]
    fn a_session_that_is_new_or_stands_differently_is_sent_as_its_card_and_one_removed_as_gone() {
        let still = Still::new(vec![asking()]);
        let (_, watch) = hello("hash", "Studio Mac", false, &still, &seeing(Vec::new()));
        // Started.
        let started = seeing(vec![card("shell-3", SessionState::Running, 1)]);
        let (tick, watch) = next(&watch, true, false, &still, &started);
        assert_eq!(tick.events, [Event::Session(card("shell-3", SessionState::Running, 1))]);
        assert!(text(&tick).starts_with("event: session\ndata: {\"id\":\"shell-3\","), "{}", text(&tick));
        // Its program writes: its version grows with every byte, and
        // nothing is sent here. That is what its own stream is for.
        let written = seeing(vec![card("shell-3", SessionState::Running, 900)]);
        let (tick, watch) = next(&watch, true, false, &still, &written);
        assert_eq!(tick, Tick::default());
        assert_eq!(watch.quiet, 1, "a quiet tick, as far as the ping goes");
        // Its program ends: the card says how.
        let ended = seeing(vec![card("shell-3", SessionState::Ended(Ended::Code(0)), 901)]);
        let (tick, watch) = next(&watch, true, false, &still, &ended);
        assert_eq!(tick.events, [Event::Session(card("shell-3", SessionState::Ended(Ended::Code(0)), 901))]);
        assert_eq!(next(&watch, true, false, &still, &ended).0, Tick::default(), "sent once");
        // Removed, while another is started.
        let other = seeing(vec![card("claude-4", SessionState::Asked, 0)]);
        let (tick, watch) = next(&watch, true, false, &still, &other);
        assert_eq!(tick.events, [Event::SessionGone(Gone { id: "shell-3".into() }), Event::Session(card("claude-4", SessionState::Asked, 0))]);
        assert_eq!(text(&tick).lines().next(), Some("event: session_gone"));
        assert_eq!(watch.sessions.keys().collect::<Vec<_>>(), ["claude-4"]);
    }

    #[test]
    fn a_switch_for_the_sessions_that_moves_sends_a_whole_new_hello() {
        let still = Still::new(vec![asking()]);
        let cards = vec![card("shell-3", SessionState::Running, 5)];
        // Seeing is off: the device is told of no session at all.
        let (event, watch) = hello("hash", "Studio Mac", false, &still, &Terminals::default());
        let Event::Hello(welcome) = event else { panic!("the first event is not hello") };
        assert_eq!((welcome.sessions.len(), welcome.may), (0, May::default()));
        assert_eq!(next(&watch, true, false, &still, &Terminals::default()).0, Tick::default());
        // Switched on: everything again, with the sessions.
        let (tick, watch) = next(&watch, true, false, &still, &seeing(cards.clone()));
        let [Event::Hello(welcome)] = tick.events.as_slice() else { panic!("no hello: {tick:?}") };
        assert_eq!((&welcome.sessions, welcome.may, &welcome.instances), (&cards, SEEING, &vec![asking()]));
        assert_eq!(next(&watch, true, false, &still, &seeing(cards.clone())).0, Tick::default());
        // Another switch moves: a hello again, which says so.
        let typing = Terminals { may: May { type_into_sessions: true, ..SEEING }, cards: cards.clone(), missions: None };
        let (tick, watch) = next(&watch, true, false, &still, &typing);
        assert!(matches!(tick.events.as_slice(), [Event::Hello(welcome)] if welcome.may.type_into_sessions), "{tick:?}");
        // Switched off again: a hello with no session in it, and none after.
        let (tick, watch) = next(&watch, true, false, &still, &Terminals::default());
        assert!(matches!(tick.events.as_slice(), [Event::Hello(welcome)] if welcome.sessions.is_empty() && welcome.may == May::default()), "{tick:?}");
        assert!(watch.sessions.is_empty());
    }

    #[test]
    fn a_removed_device_is_told_of_no_session_that_changed_meanwhile() {
        let still = Still::new(vec![asking()]);
        let (_, watch) = hello("hash", "Studio Mac", false, &still, &seeing(Vec::new()));
        let (tick, _) = next(&watch, false, false, &still, &seeing(vec![card("shell-3", SessionState::Running, 1)]));
        assert!(matches!(tick.events.as_slice(), [Event::Bye(_)]), "{tick:?}");
    }

    #[test]
    fn a_local_programs_watch_stays_local_through_a_new_hello() {
        let still = Still::new(vec![asking()]);
        let (_, watch) = hello("", "Studio Mac", false, &still, &Terminals::default());
        let local = Watch { local: true, ..watch };
        let (tick, after) = next(&local, true, true, &still, &Terminals::default());
        assert!(matches!(tick.events.as_slice(), [Event::Hello(_)]), "{tick:?}");
        assert!(after.local);
    }

    #[test]
    fn fifteen_seconds_of_quiet_send_a_ping() {
        let still = Still::new(vec![asking()]);
        let mut watch = started(&still);
        for _ in 1..QUIET_TICKS {
            let (tick, after) = next(&watch, true, false, &still, &Terminals::default());
            assert!(!tick.ping);
            watch = after;
        }
        let (tick, after) = next(&watch, true, false, &still, &Terminals::default());
        assert!(tick.ping);
        assert_eq!(after.quiet, 0);
        assert_eq!(text(&tick), PING);
    }
}
