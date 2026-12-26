//! Which presses talk to another machine. The window runs those on a
//! background thread (`over_the_network` in `main.rs`), and the connection
//! card says what they are doing meanwhile; every other press runs at once.
//!
//! | a press                                 | reaches            | the card says meanwhile |
//! |-----------------------------------------|--------------------|-------------------------|
//! | the connect card's Link box (Connect)   | `connect_by_link`  | Connecting…             |
//! | the connect card's Address box (Look)   | `look_at_server`   | Looking at the server…  |
//! | the looked card's Code box (pair)       | `pair_with_server` | Pairing…                |
//! | "Sessions on the server" (the server page) | `far_sessions`  | Asking the server…      |
//! | a far session's Attach                  | `attach_session`   | Attaching…              |
//! | "+ shell there"                         | `start_session`, in the connect mode | Opening it on the server… |
//! | Stop, on a session that runs on another dry | `stop_session` | Stopping it on the server… |
//!
//! A form's button calls `save_data` with the form's object (`connect`,
//! `looked`); `live::save` hands that on to the tool. So the decision reads
//! the object as well as the tool's name.

use dry_core::ui::{Call, Given, Word, word};

/// What the connection card says while a press waits on another machine.
pub const CONNECTING: Word = word::PAIRING_CONNECTING;
pub const LOOKING: Word = word::PAIRING_LOOKING;
pub const PAIRING: Word = word::PAIRING_PAIRING;
pub const ASKING: Word = word::PAIRING_ASKING;
pub const ATTACHING: Word = word::PAIRING_ATTACHING;
pub const OPENING_THERE: Word = word::PAIRING_OPENING_THERE;
pub const STOPPING_THERE: Word = word::PAIRING_STOPPING_THERE;

/// Whether a press talks to another machine while it runs, and if so what
/// the connection card says meanwhile; `None` for every other press. The
/// window runs these on a background thread, so it never waits for the
/// network (up to the client's connecting time, 10 s).
///
/// A press is one of them when it names a network tool, or when it is the
/// button of a `connect` or `looked` form: those keep what is typed
/// through `save_data`, which `live::save` hands on to the network tools.
/// Decides only: it reads the call, never what was typed.
///
/// So are the presses of the connect mode: listing a server's sessions,
/// attaching to one, opening one there, and stopping one that runs there
/// (a session is known to run there by its id: `sessions::far`).
pub fn over_the_network(call: &Call) -> Option<Word> {
    match call.tool.replace('-', "_").as_str() {
        "connect_by_link" => return Some(CONNECTING),
        "look_at_server" => return Some(LOOKING),
        "pair_with_server" => return Some(PAIRING),
        "far_sessions" => return Some(ASKING),
        "attach_session" => return Some(ATTACHING),
        "start_session" => return (fixed_words(call, "mode") == Some("connect")).then_some(OPENING_THERE),
        "stop_session" => return fixed_words(call, "id").is_some_and(crate::sessions::far::is_far).then_some(STOPPING_THERE),
        "save_data" => {}
        _ => return None,
    }
    // As `live::save` decides: the link when the form has one, else the address.
    match fixed_words(call, "place")? {
        "connect" if names_a_value(call, "link") => Some(CONNECTING),
        "connect" => Some(LOOKING),
        "looked" => Some(PAIRING),
        _ => None,
    }
}

/// The words a call gives its argument `name`, when the page fixed them.
fn fixed_words<'a>(call: &'a Call, name: &str) -> Option<&'a str> {
    let (_, given) = call.with.iter().find(|(given_name, _)| &**given_name == name)?;
    match given {
        Given::Words(words) => Some(words),
        _ => None,
    }
}

/// Whether a call's `values` holds one named `name` (a form's field).
fn names_a_value(call: &Call, name: &str) -> bool {
    let values = call.with.iter().find(|(given_name, _)| &**given_name == "values");
    match values {
        Some((_, Given::Lines(lines))) => lines.iter().any(|(value_name, _)| &**value_name == name),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::shown;
    use crate::live::Now;
    use crate::network;
    use crate::store::Database;
    use dry_core::ui::Ui;
    use dry_core::{Look, Theme};
    use std::collections::BTreeMap;

    /// Every press on every shipped page that reaches another machine is
    /// found, and runs off the window's thread: the Connect and Look boxes
    /// of the connect card and the code box of the looked card, on the
    /// server page (the home page is its engine's now, and leaves both
    /// ends of a server to that page); and there the two
    /// buttons that ask the paired server about its sessions. No other
    /// press is sent there.
    #[test]
    fn every_press_that_talks_to_another_machine_is_found_on_the_pages() {
        let store = Database::in_memory();
        let look = Look::new(vec![Theme::default_theme()]);
        let ui = Ui::shipped();
        let now = Now {
            ui,
            look: &look,
            page: "home",
            opens: "dashboard",
            pet: "cat",
            pets: &["cat".to_string()],
            reactions: dry_core::pet::Reactions::All,
            low_power: dry_core::LowPower::System,
            pending: &[],
            notes: &[],
            instances: &[shown::sample()],
            opened: Some("helper-1"),
            answered_by: &BTreeMap::new(),
            known_here: None,
            models: &[],
            new_asks: "local",
            may_start: true,
            network: &network::sample(),
            kept: &[],
            artifacts: None,
            sessions: &crate::sessions::shown::sample(),
            keys: &[],
            workspace: &crate::workspace::Layout::default(),
            engines: &crate::instances::engines(None),
            engine: "helper", own: None,
            asks: &[],
            agents_work: &crate::place::Wish::default(),
            marks: &crate::tools::may::Marks::default(),
            voice: &dry_core::voice::Settings::default(),
            voices: &[],
            who: &crate::models::Current::default(),
            speaks_as_the_app: true,
            own_tools: &[],
            pictures: &Default::default(),
            quests: &crate::tasks::Shown::default(),
            chats: &[],
            parts: &crate::parts::Shown::default(),
        };
        let data = crate::state::shown_data(&store, now, &mut Vec::new());
        let mut found: Vec<(String, Word)> = Vec::new();
        for (id, call) in ui.presses(&data) {
            if let Some(says) = over_the_network(&call) {
                found.push((id, says));
            }
        }
        // In the page's order: the looked card stands above the connect card.
        let says: Vec<Word> = found.iter().map(|(_, says)| *says).collect();
        assert_eq!(says, [PAIRING, CONNECTING, LOOKING, ASKING, OPENING_THERE], "{found:?}");
        // A tool named by a page or by an agent is sent there too.
        for (tool, says) in [("connect_by_link", CONNECTING), ("look-at-server", LOOKING), ("pair_with_server", PAIRING), ("far-sessions", ASKING), ("attach_session", ATTACHING)] {
            let call = Call { tool: tool.into(), with: Vec::new().into() };
            assert_eq!(over_the_network(&call), Some(says));
        }
        assert_eq!(over_the_network(&Call { tool: "disconnect".into(), with: Vec::new().into() }), None);
    }

    /// Starting and stopping a session talks to another machine only when
    /// the session is one of another dry's: a session of this machine is
    /// started and stopped at once, on the window's thread, as before.
    #[test]
    fn a_session_is_started_or_stopped_over_the_network_only_when_it_runs_on_another_dry() {
        let words = |value: &str| Given::Words(value.into());
        let call = |tool: &str, with: Vec<(&str, &str)>| Call { tool: tool.into(), with: with.into_iter().map(|(name, value)| (name.into(), words(value))).collect::<Vec<_>>().into() };
        assert_eq!(over_the_network(&call("start-session", vec![("kind", "shell"), ("mode", "connect")])), Some(OPENING_THERE));
        assert_eq!(over_the_network(&call("start-session", vec![("kind", "shell"), ("mode", "native")])), None);
        assert_eq!(over_the_network(&call("start-session", vec![("kind", "shell")])), None);
        // (An id no other test has: a far session is known by its id.)
        let store = Database::in_memory();
        let far = crate::sessions::far::Far { server: "p".repeat(43), name: "Studio Mac".into(), id: "shell-1".into() };
        let session = crate::sessions::Session { id: "shell-20201".into(), number: 20201, kind: "shell".into(), mode: dry_core::machine::Mode::Connect, folder: String::new(), ran: true, run: None, state: crate::sessions::State::Running };
        crate::sessions::far::write(&store, &session, &far).unwrap();
        assert_eq!(over_the_network(&call("stop-session", vec![("id", "shell-20201")])), Some(STOPPING_THERE));
        assert_eq!(over_the_network(&call("stop-session", vec![("id", "shell-20202")])), None);
        // Removing one only forgets it here: nothing is asked of anybody.
        assert_eq!(over_the_network(&call("remove-session", vec![("id", "shell-20201")])), None);
        crate::sessions::far::forget("shell-20201");
    }

}
