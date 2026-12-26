//! Grants: the one place that decides what a paired device may do. Every
//! route and every stream that used to read one of the person's switches
//! asks here instead, with the device's own grant and the switches.
//!
//! ```text
//!   a request, or a stream's wake ──► the device, read again by its token's hash
//!                                        │ its grant, as kept now
//!                                        ▼
//!                       allowed(grant, switches) ──► Allowed ──► may(wants)? ──► the route goes on
//!                                                                    └─ no ──► refusal(grant, wants): 403, a sentence
//! ```
//!
//! **A device with a grant is asked of its grant alone; a device without
//! one is asked of the person's switches, exactly as before there were
//! grants.** The switches of a device with a grant are not even read.
//!
//! | what is asked                                  | `watch` | `control` | no grant: the switch |
//! |------------------------------------------------|---------|-----------|----------------------|
//! | see the sessions (list, screen, output), the missions | yes     | yes       | `may_see_sessions`   |
//! | type into a session, size, stop, remove it     | no      | yes       | `may_type`           |
//! | open a session, or an ended one again          | no      | yes       | `may_open_sessions`  |
//! | start an instance                              | no      | yes       | `may_start`          |
//! | say to an instance, stop it or a mission, try again, shorten | no     | yes       | always, as before    |
//! | answer an instance's question                  | no      | yes       | `may_answer`         |
//! | see which programs here can think              | yes     | yes       | always               |
//! | work as you: let a program of yours think, start a run whose program has its own tools, speak to it or to a mission | no | yes | never |
//!
//! Seeing the instances is not in the table: every paired device does, as
//! before, a watching one too. And nothing here can be widened by a
//! device: what a device may name stays an id and a kind (`sessions.rs`),
//! a tool stays a local program's (`calls.rs`), and a grant is written on
//! the server's own machine only (no route takes one).
//!
//! Everything here decides and does nothing: the grant and the switches
//! are given, so each cell of the table is tested without a server.

use dry_core::instances::Action;
use dry_core::remote::{Code, Grant, May, Problem};

/// The person's switches for paired devices, as they are now. They count
/// for a device that has no grant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Global {
    /// The three switches for the sessions.
    pub may: May,
    /// A paired device may start an instance.
    pub may_start: bool,
    /// A paired device may answer an instance's question.
    pub may_answer: bool,
}

/// One thing a device wants to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    /// List the sessions, read a screen, follow what a program writes.
    SeeSessions,
    /// Type into a session, size it, stop it, remove it.
    TypeIntoSessions,
    /// Open a new session of a kind, or an ended one again.
    OpenSessions,
    /// Start a new instance.
    StartInstances,
    /// Say something to an instance, stop it, try it again, shorten its run.
    SteerInstances,
    /// Answer an instance's question with a yes or a no.
    Answer,
    /// Have done here what the person could do in a terminal: a program of
    /// theirs asked, with their sign-in; a run, in a folder of theirs, whose
    /// program has its own tools.
    WorkAsYou,
}

/// What an action on the instances asks for. Every action is named, so a
/// new one cannot be added without saying here which row it belongs to.
pub fn wanted_by(action: &Action) -> Wants {
    match action {
        Action::Start { begin, .. } if !begin.is_empty() => Wants::WorkAsYou,
        Action::Start { .. } => Wants::StartInstances,
        Action::Allow { .. } => Wants::Answer,
        Action::Say { .. } | Action::Stop { .. } | Action::Again { .. } | Action::Shorten { .. } => Wants::SteerInstances,
    }
}

/// Everything one device may do now: one true-or-false for each `Wants`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    pub see_sessions: bool,
    pub type_into_sessions: bool,
    pub open_sessions: bool,
    pub start_instances: bool,
    pub steer_instances: bool,
    pub answer: bool,
    pub work_as_you: bool,
}

/// What a device let in to watch may do: see, and nothing else.
const WATCH: Allowed = Allowed { see_sessions: true, type_into_sessions: false, open_sessions: false, start_instances: false, steer_instances: false, answer: false, work_as_you: false };

/// What a device let in as the remote control may do: all of it.
const CONTROL: Allowed = Allowed { see_sessions: true, type_into_sessions: true, open_sessions: true, start_instances: true, steer_instances: true, answer: true, work_as_you: true };

/// What a device with this grant may do. The one rule: a grant is all that
/// counts for a device that has one, and `global` (the person's switches)
/// is read only for a device that has none.
// (`impl FnOnce() -> Global`: a small function that reads the switches,
// called at most once, and not at all for a device with a grant.)
pub fn allowed(grant: Option<Grant>, global: impl FnOnce() -> Global) -> Allowed {
    match grant {
        Some(Grant::Watch) => WATCH,
        Some(Grant::Control) => CONTROL,
        None => {
            let global = global();
            Allowed {
                see_sessions: global.may.see_sessions,
                type_into_sessions: global.may.type_into_sessions,
                open_sessions: global.may.open_sessions,
                start_instances: global.may_start,
                // No switch ever stood before these: a paired device steers.
                steer_instances: true,
                answer: global.may_answer,
                // Nor is there one for this: only a grant given on this machine lets a device.
                work_as_you: false,
            }
        }
    }
}

impl Allowed {
    /// Whether this one thing is allowed.
    pub fn may(&self, wants: Wants) -> bool {
        match wants {
            Wants::SeeSessions => self.see_sessions,
            Wants::TypeIntoSessions => self.type_into_sessions,
            Wants::OpenSessions => self.open_sessions,
            Wants::StartInstances => self.start_instances,
            Wants::SteerInstances => self.steer_instances,
            Wants::Answer => self.answer,
            Wants::WorkAsYou => self.work_as_you,
        }
    }

    /// What of it concerns the sessions, as a `hello` tells a device.
    pub fn sessions(&self) -> May {
        May { see_sessions: self.see_sessions, type_into_sessions: self.type_into_sessions, open_sessions: self.open_sessions }
    }
}

/// `Ok` when a device with this grant may do what it asks; else the
/// refusal to send it. The switches are read as `allowed` reads them.
pub fn asks(grant: Option<Grant>, global: impl FnOnce() -> Global, wants: Wants) -> Result<(), Problem> {
    if allowed(grant, global).may(wants) {
        return Ok(());
    }
    Err(refusal(grant, wants))
}

/// Why a device with this grant may not do what it asked: for one with no
/// grant, the switch that is off, in the words and with the code it always
/// had; for one let in to watch, that it only watches, and what it tried.
pub fn refusal(grant: Option<Grant>, wants: Wants) -> Problem {
    match grant {
        Some(_) => watch_only(wants),
        None => switched_off(wants),
    }
}

/// The refusal for a device that was let in to watch.
fn watch_only(wants: Wants) -> Problem {
    let tried = match wants {
        Wants::SeeSessions => "it is shown the sessions, and asks nothing more",
        Wants::TypeIntoSessions => "it types nothing, and sizes, stops and removes no session",
        Wants::OpenSessions => "it opens no session",
        Wants::StartInstances => "it starts no instance",
        Wants::SteerInstances => "it says nothing to an instance, and stops neither one nor a mission",
        Wants::Answer => "it answers no question",
        Wants::WorkAsYou => "it has nothing done here in your name",
    };
    Problem::new(Code::WatchOnly, format!("This device was let in to watch only: {tried}. On the server's own machine it can be made the remote control."))
}

/// The refusal for a device with no grant: the person's switch is off.
fn switched_off(wants: Wants) -> Problem {
    match wants {
        Wants::SeeSessions => Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server."),
        Wants::TypeIntoSessions => Problem::new(Code::TypingOff, "Typing into the server's sessions from another device is switched off on the server."),
        Wants::OpenSessions => Problem::new(Code::OpeningOff, "Opening a session from another device is switched off on the server."),
        Wants::StartInstances => Problem::new(Code::StartOff, "Starting an instance from another device is switched off on the server."),
        Wants::Answer => Problem::new(Code::AnswerOff, "Answering an instance's question from another device is switched off on the server."),
        Wants::WorkAsYou => Problem::new(Code::ControlOnly, "This works with all the rights you have on the server's machine, so only its remote control may ask for it. A device is made that on the server's own machine."),
        // No switch refuses this, so it is never sent; the line keeps the
        // table whole.
        Wants::SteerInstances => Problem::new(Code::Internal, "Steering an instance has no switch: this refusal should not be seen."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::instances::Begin;

    const ALL_WANTS: [Wants; 7] = [Wants::SeeSessions, Wants::TypeIntoSessions, Wants::OpenSessions, Wants::StartInstances, Wants::SteerInstances, Wants::Answer, Wants::WorkAsYou];

    /// Every setting of the five switches: 32 of them.
    fn every_global() -> Vec<Global> {
        (0..32u8)
            .map(|bits| {
                let on = |bit: u8| bits & (1 << bit) != 0;
                Global { may: May { see_sessions: on(0), type_into_sessions: on(1), open_sessions: on(2) }, may_start: on(3), may_answer: on(4) }
            })
            .collect()
    }

    /// What a device with this grant may do, under these switches, in the
    /// order of `ALL_WANTS`.
    fn row(grant: Option<Grant>, global: Global) -> [bool; 7] {
        ALL_WANTS.map(|wants| allowed(grant, || global).may(wants))
    }

    #[test]
    fn a_watching_device_sees_the_sessions_whatever_the_switches_say() {
        for global in every_global() {
            assert!(allowed(Some(Grant::Watch), || global).see_sessions, "{global:?}");
        }
    }

    #[test]
    fn a_watching_device_types_sizes_stops_and_removes_nothing_whatever_the_switches_say() {
        for global in every_global() {
            assert!(!allowed(Some(Grant::Watch), || global).type_into_sessions, "{global:?}");
        }
    }

    #[test]
    fn a_watching_device_opens_no_session_and_starts_no_instance_whatever_the_switches_say() {
        for global in every_global() {
            let watch = allowed(Some(Grant::Watch), || global);
            assert_eq!((watch.open_sessions, watch.start_instances), (false, false), "{global:?}");
        }
    }

    #[test]
    fn a_watching_device_says_nothing_stops_nothing_and_answers_nothing_whatever_the_switches_say() {
        for global in every_global() {
            let watch = allowed(Some(Grant::Watch), || global);
            assert_eq!((watch.steer_instances, watch.answer), (false, false), "{global:?}");
        }
    }

    #[test]
    fn a_watching_devices_whole_row_is_see_and_nothing_else() {
        for global in every_global() {
            assert_eq!(row(Some(Grant::Watch), global), [true, false, false, false, false, false, false], "{global:?}");
        }
    }

    #[test]
    fn a_controlling_device_may_do_all_of_it_whatever_the_switches_say() {
        for global in every_global() {
            assert_eq!(row(Some(Grant::Control), global), [true; 7], "{global:?}");
        }
    }

    #[test]
    fn a_device_without_a_grant_sees_the_sessions_only_while_that_switch_is_on() {
        for global in every_global() {
            assert_eq!(allowed(None, || global).see_sessions, global.may.see_sessions, "{global:?}");
        }
    }

    #[test]
    fn a_device_without_a_grant_types_only_while_that_switch_is_on() {
        for global in every_global() {
            assert_eq!(allowed(None, || global).type_into_sessions, global.may.type_into_sessions, "{global:?}");
        }
    }

    #[test]
    fn a_device_without_a_grant_opens_and_starts_only_while_each_switch_is_on() {
        for global in every_global() {
            let ordinary = allowed(None, || global);
            assert_eq!((ordinary.open_sessions, ordinary.start_instances), (global.may.open_sessions, global.may_start), "{global:?}");
        }
    }

    #[test]
    fn a_device_without_a_grant_steers_always_and_answers_only_while_that_switch_is_on() {
        for global in every_global() {
            let ordinary = allowed(None, || global);
            assert_eq!((ordinary.steer_instances, ordinary.answer), (true, global.may_answer), "{global:?}");
        }
    }

    #[test]
    fn only_the_remote_control_has_things_done_as_the_person_whatever_the_switches_say() {
        for global in every_global() {
            let may = |grant| allowed(grant, || global).work_as_you;
            assert_eq!([may(None), may(Some(Grant::Watch)), may(Some(Grant::Control))], [false, false, true], "{global:?}");
        }
        assert_eq!(asks(None, Global::default, Wants::WorkAsYou).unwrap_err().code, Code::ControlOnly);
    }

    #[test]
    fn each_switch_moves_its_own_cell_of_a_device_without_a_grant_and_no_other() {
        let off = Global::default();
        assert_eq!(row(None, off), [false, false, false, false, true, false, false]);
        let see = Global { may: May { see_sessions: true, ..May::default() }, ..off };
        assert_eq!(row(None, see), [true, false, false, false, true, false, false]);
        let typing = Global { may: May { type_into_sessions: true, ..May::default() }, ..off };
        assert_eq!(row(None, typing), [false, true, false, false, true, false, false]);
        let open = Global { may: May { open_sessions: true, ..May::default() }, ..off };
        assert_eq!(row(None, open), [false, false, true, false, true, false, false]);
        assert_eq!(row(None, Global { may_start: true, ..off }), [false, false, false, true, true, false, false]);
        assert_eq!(row(None, Global { may_answer: true, ..off }), [false, false, false, false, true, true, false]);
    }

    #[test]
    fn every_action_on_the_instances_has_its_row() {
        let id = || "i1".to_string();
        assert_eq!(wanted_by(&Action::Start { engine: "helper".into(), words: None, begin: Default::default() }), Wants::StartInstances);
        let theirs = Begin::in_folder("~/notes");
        assert_eq!(wanted_by(&Action::Start { engine: "helper".into(), words: None, begin: theirs }), Wants::WorkAsYou, "in a folder of the person's");
        assert_eq!(wanted_by(&Action::Allow { id: id(), call: "call-1".into(), yes: true }), Wants::Answer);
        assert_eq!(wanted_by(&Action::Allow { id: id(), call: "call-1".into(), yes: false }), Wants::Answer, "a no is an answer too");
        for steers in [Action::Say { id: id(), words: "hi".into() }, Action::Stop { id: id() }, Action::Again { id: id() }, Action::Shorten { id: id() }] {
            assert_eq!(wanted_by(&steers), Wants::SteerInstances, "{steers:?}");
            // So a watching device does none of them, and a controlling one all.
            assert!(asks(Some(Grant::Watch), Global::default, wanted_by(&steers)).is_err());
            assert!(asks(Some(Grant::Control), Global::default, wanted_by(&steers)).is_ok());
        }
    }

    #[test]
    fn the_switches_of_a_device_with_a_grant_are_never_read() {
        for grant in [Grant::Watch, Grant::Control] {
            for wants in ALL_WANTS {
                // (A closure that stops the test if it is ever called.)
                let _ = asks(Some(grant), || panic!("the switches were read for a device with a grant"), wants);
            }
        }
    }

    #[test]
    fn what_a_hello_says_of_the_sessions_is_the_three_of_the_row() {
        assert_eq!(allowed(Some(Grant::Watch), Global::default).sessions(), May { see_sessions: true, type_into_sessions: false, open_sessions: false });
        assert_eq!(allowed(Some(Grant::Control), Global::default).sessions(), May { see_sessions: true, type_into_sessions: true, open_sessions: true });
        let only_typing = Global { may: May { type_into_sessions: true, ..May::default() }, ..Global::default() };
        assert_eq!(allowed(None, || only_typing).sessions(), only_typing.may);
    }

    #[test]
    fn a_device_without_a_grant_is_refused_with_the_code_and_sentence_its_switch_always_had() {
        let off = Global::default;
        let said = |wants: Wants| asks(None, off, wants).unwrap_err();
        assert_eq!(said(Wants::SeeSessions), Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server."));
        assert_eq!(said(Wants::TypeIntoSessions), Problem::new(Code::TypingOff, "Typing into the server's sessions from another device is switched off on the server."));
        assert_eq!(said(Wants::OpenSessions), Problem::new(Code::OpeningOff, "Opening a session from another device is switched off on the server."));
        assert_eq!(said(Wants::StartInstances), Problem::new(Code::StartOff, "Starting an instance from another device is switched off on the server."));
        assert_eq!(said(Wants::Answer), Problem::new(Code::AnswerOff, "Answering an instance's question from another device is switched off on the server."));
        assert_eq!(asks(None, off, Wants::SteerInstances), Ok(()), "no switch stands before steering");
    }

    #[test]
    fn a_watching_device_is_refused_each_thing_with_a_sentence_of_its_own_and_one_code() {
        let mut sentences = Vec::new();
        for wants in ALL_WANTS.into_iter().filter(|wants| *wants != Wants::SeeSessions) {
            let refused = asks(Some(Grant::Watch), Global::default, wants).unwrap_err();
            assert_eq!((refused.code, refused.code.status()), (Code::WatchOnly, 403), "{wants:?}");
            assert!(refused.error.starts_with("This device was let in to watch only: it "), "{}", refused.error);
            assert!(refused.error.ends_with(" On the server's own machine it can be made the remote control."), "{}", refused.error);
            sentences.push(refused.error);
        }
        assert_eq!(sentences[0], "This device was let in to watch only: it types nothing, and sizes, stops and removes no session. On the server's own machine it can be made the remote control.");
        sentences.sort();
        sentences.dedup();
        assert_eq!(sentences.len(), 6, "each thing has its own sentence");
        assert_eq!(asks(Some(Grant::Watch), Global::default, Wants::SeeSessions), Ok(()));
        for wants in ALL_WANTS {
            assert_eq!(asks(Some(Grant::Control), Global::default, wants), Ok(()), "{wants:?}");
        }
    }
}
