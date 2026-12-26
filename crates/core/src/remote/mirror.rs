//! A mirror: a client's copy of a far server's instances. The client's
//! loop reads events off the stream and hands each to the mirror; the
//! mirror decides what they change. The loop does the network; the mirror
//! does none, so every change it makes is tested here without one.
//!
//! ```text
//!   stream ──► client loop ──► mirror.heard(event)
//!                          ──► mirror.lost(why)        (the connection dropped)
//!                          ──► mirror.refused(problem) (an action came back refused)
//!   window ◄── Remote reads the mirror
//! ```
//!
//! | heard            | the mirror                                          |
//! |------------------|-----------------------------------------------------|
//! | `hello`          | replaces everything, and is live                    |
//! | `instance`       | replaces that one instance, or adds it              |
//! | `growing`        | sets or ends that instance's growing answer         |
//! | `gone`           | removes that instance                               |
//! | `bye`            | is removed (device forgotten) or lost (other cause) |
//!
//! Only a server that said hello in this protocol is mirrored: until then,
//! any other event is skipped. A removed device keeps nothing it was shown,
//! and stays removed until it pairs again.
//!
//! Every change grows `version`, so a window knows to read everything again,
//! except `growing`: that comes several times a second and changes one
//! line, so a window looks at that line by itself (`Instances::growing`).

use super::{Code, Event, Growth, PROTOCOL, Problem, Welcome, other_protocol};
use crate::instances::{Link, Shown};
use serde::{Deserialize, Serialize};

/// The most notes a mirror keeps; older ones are dropped, so a long
/// session does not grow without end.
pub const MOST_NOTES: usize = 20;

/// A client's copy of one server's instances. Plain data.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mirror {
    /// How the server is reached now.
    pub link: Link,
    /// The server's name, once it said hello.
    pub name: String,
    /// Whether this client may start instances there.
    pub may_start: bool,
    /// The server's instances, whole, in the server's order.
    pub shown: Vec<Shown>,
    /// Sentences for the person, oldest first: refusals and problems.
    pub notes: Vec<String>,
    /// Grows with every change but a `growing` one.
    pub version: u64,
}

impl Mirror {
    /// An empty mirror of the server at this address, connecting.
    pub fn new(to: &str) -> Mirror {
        Mirror {
            link: Link::Connecting { to: to.to_string() },
            name: String::new(),
            may_start: false,
            shown: Vec::new(),
            notes: Vec::new(),
            version: 0,
        }
    }

    /// Take one event from the stream.
    pub fn heard(&mut self, event: Event) {
        // Before a hello in this protocol, only a hello (or a bye) is taken:
        // instances of a server that was not welcomed are not shown.
        let welcomed = matches!(self.link, Link::Live { .. });
        let opens = matches!(event, Event::Hello(_) | Event::Bye(_));
        if !welcomed && !opens {
            return;
        }
        match event {
            // (`return`: the version stays as it is.)
            Event::Growing(growth) => return self.grew(growth),
            Event::Hello(welcome) => self.welcomed(welcome),
            Event::Instance(shown) => self.replace(shown),
            Event::Gone(gone) => self.shown.retain(|shown| shown.instance.id != gone.id),
            // A server's sessions and missions are not mirrored yet: nothing changes.
            Event::Session(_) | Event::SessionGone(_) | Event::Mission(_) | Event::MissionGone(_) => return,
            Event::Bye(problem) => self.refused(problem),
        }
        self.version += 1;
    }

    /// Take one event as it came on the stream. One this version does not
    /// know is skipped; one that does not read, or that the reader dropped
    /// as too long, becomes a note, and the stream goes on. Says whether
    /// the device was removed, which ends the stream.
    pub fn took(&mut self, name: &str, data: &str) -> bool {
        match Event::read(name, data) {
            Ok(Some(event)) => self.heard(event),
            Ok(None) => {}
            Err(why) => self.refused(Problem::new(Code::Unknown, why)),
        }
        self.is_removed()
    }

    /// Whether the server removed this device: it is not asked again.
    pub fn is_removed(&self) -> bool {
        matches!(self.link, Link::Removed { .. })
    }

    /// The connection dropped; the client tries again. What was shown stays
    /// shown, so the person still sees the last state.
    pub fn lost(&mut self, why: &str) {
        // A removed device stays removed: a lost connection does not make it
        // worth trying again.
        if let Link::Removed { .. } = self.link {
            return;
        }
        self.link = Link::Lost { to: self.address(), why: why.to_string() };
        self.version += 1;
    }

    /// The server refused something: an action, or this device. The reason
    /// becomes a note; a refused device is removed and not tried again.
    pub fn refused(&mut self, problem: Problem) {
        if problem.code == Code::NotPaired {
            self.link = Link::Removed { to: self.address() };
            // The server said this device may no longer see its instances,
            // so the copies of their runs are not kept either.
            self.shown.clear();
        }
        self.note(problem.error);
        self.version += 1;
    }

    /// A hello: everything the server has, which replaces everything here.
    /// A server that speaks another protocol is not mirrored at all.
    fn welcomed(&mut self, welcome: Welcome) {
        if welcome.protocol != PROTOCOL {
            let why = other_protocol(welcome.protocol);
            self.link = Link::Lost { to: self.address(), why };
            return;
        }
        self.link = Link::Live { to: self.address() };
        self.name = welcome.name;
        self.may_start = welcome.may_start;
        self.shown = welcome.instances;
    }

    /// The model of one instance wrote more, or writes no more. One not
    /// shown here is passed by.
    fn grew(&mut self, growth: Growth) {
        if let Some(shown) = self.shown.iter_mut().find(|shown| shown.instance.id == growth.id) {
            shown.growing = growth.growing;
        }
    }

    /// One instance, whole: in the place of the one with its id, or added at the end.
    fn replace(&mut self, shown: Shown) {
        match self.shown.iter_mut().find(|known| known.instance.id == shown.instance.id) {
            Some(known) => *known = shown,
            None => self.shown.push(shown),
        }
    }

    /// Keep one more note, dropping the oldest past `MOST_NOTES`.
    fn note(&mut self, words: String) {
        self.notes.push(words);
        if self.notes.len() > MOST_NOTES {
            let extra = self.notes.len() - MOST_NOTES;
            // (`drain(..extra)`: remove the first `extra` notes, the oldest.)
            self.notes.drain(..extra);
        }
    }

    /// The server's address, from the link. Empty for `Here`, which a mirror never is.
    fn address(&self) -> String {
        match &self.link {
            Link::Here => String::new(),
            Link::Connecting { to } | Link::Live { to } | Link::Lost { to, .. } | Link::Removed { to } => to.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Gone, May};
    use super::*;
    use crate::engine::wire::Growing;
    use crate::instances::fixture::asking;

    const TO: &str = "192.168.1.20:8443";

    fn welcome(instances: Vec<Shown>) -> Event {
        Event::Hello(Welcome { protocol: PROTOCOL, name: "Studio Mac".into(), may_start: false, instances, sessions: Vec::new(), may: May::default() })
    }

    /// A copy of the fixture's instance under another id.
    fn other(id: &str) -> Shown {
        let mut shown = asking();
        shown.instance.id = id.into();
        shown
    }

    #[test]
    fn a_hello_replaces_everything_and_the_link_is_live() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking(), other("i2")]));
        mirror.heard(welcome(vec![other("i3")]));
        assert_eq!(mirror.shown, [other("i3")]);
        assert_eq!(mirror.name, "Studio Mac");
        assert_eq!(mirror.link, Link::Live { to: TO.into() });
        assert_eq!(mirror.version, 2);
    }

    #[test]
    fn an_instance_event_replaces_its_own_instance_or_adds_it() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking()]));
        let mut changed = asking();
        changed.instance.version = 5;
        mirror.heard(Event::Instance(changed.clone()));
        mirror.heard(Event::Instance(other("i2")));
        assert_eq!(mirror.shown, [changed, other("i2")]);
    }

    /// The answer so far is shown as it comes, without a new version, and is
    /// gone when the instance comes with the whole one.
    #[test]
    fn a_growing_answer_is_kept_until_the_instance_comes_whole() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking()]));
        let version = mirror.version;
        let growing = Growing { words: "So far".into(), ..Growing::default() };
        let grew = |id: &str, growing: Option<&Growing>| Event::Growing(Growth { id: id.into(), growing: growing.cloned() });
        mirror.heard(grew("i1", Some(&growing)));
        mirror.heard(grew("i9", Some(&growing)));
        assert_eq!(mirror.shown[0].growing, Some(growing.clone()));
        assert_eq!((mirror.shown.len(), mirror.version), (1, version));
        mirror.heard(Event::Instance(asking()));
        assert_eq!(mirror.shown[0].growing, None);

        mirror.heard(grew("i1", Some(&growing)));
        mirror.heard(grew("i1", None));
        assert_eq!(mirror.shown[0].growing, None);
    }

    #[test]
    fn gone_removes_that_instance() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking(), other("i2")]));
        mirror.heard(Event::Gone(Gone { id: "i1".into() }));
        assert_eq!(mirror.shown, [other("i2")]);
    }

    #[test]
    fn bye_for_a_removed_device_sets_removed_and_keeps_the_reason() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking()]));
        mirror.heard(Event::Bye(Problem::new(Code::NotPaired, "This device was removed on the server.")));
        assert_eq!(mirror.link, Link::Removed { to: TO.into() });
        assert_eq!(mirror.notes, ["This device was removed on the server."]);
    }

    #[test]
    fn a_lost_connection_keeps_what_was_shown() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking()]));
        mirror.lost("The connection was reset.");
        assert_eq!(mirror.link, Link::Lost { to: TO.into(), why: "The connection was reset.".into() });
        assert_eq!(mirror.shown, [asking()]);
    }

    #[test]
    fn a_hello_in_another_protocol_is_not_mirrored() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(Event::Hello(Welcome { protocol: 2, name: "Newer".into(), may_start: true, instances: vec![asking()], sessions: Vec::new(), may: May::default() }));
        assert!(mirror.shown.is_empty());
        let Link::Lost { why, .. } = &mirror.link else { panic!("{:?}", mirror.link) };
        assert_eq!(why, "The server speaks protocol 2, and this app speaks 1: update both.");
    }

    #[test]
    fn a_refused_action_is_a_note_and_only_the_newest_notes_are_kept() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![]));
        for number in 0..MOST_NOTES + 3 {
            mirror.refused(Problem::new(Code::Stale, format!("note {number}")));
        }
        assert_eq!(mirror.notes.len(), MOST_NOTES);
        assert_eq!(mirror.notes[0], "note 3");
        assert_eq!(mirror.link, Link::Live { to: TO.into() });
    }

    #[test]
    fn lost_after_removed_stays_removed() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking()]));
        mirror.refused(Problem::new(Code::NotPaired, "This device was removed on the server."));
        mirror.lost("The server ended the connection.");
        assert_eq!(mirror.link, Link::Removed { to: TO.into() });
    }

    #[test]
    fn an_instance_after_a_hello_in_another_protocol_is_not_mirrored() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(Event::Hello(Welcome { protocol: 2, name: "Newer".into(), may_start: true, instances: vec![], sessions: Vec::new(), may: May::default() }));
        mirror.heard(Event::Instance(asking()));
        assert!(mirror.shown.is_empty());
    }

    #[test]
    fn removed_clears_what_was_shown() {
        let mut mirror = Mirror::new(TO);
        mirror.heard(welcome(vec![asking()]));
        mirror.heard(Event::Bye(Problem::new(Code::NotPaired, "This device was removed on the server.")));
        assert!(mirror.shown.is_empty());
    }
}
