//! There: what this app asks the server it is paired with about that
//! server's sessions, on behalf of the person here. Each function is one
//! tool's work (`tools.rs`), or a step of stopping or removing a session
//! that runs there. Only a computer has them (`host.rs` says what the
//! others answer).
//!
//! ```text
//!   far_sessions ───────────► GET /v1/events (the switches), GET /v1/sessions ──► the list, in words, and kept for the page
//!   attach_session {id} ────► GET /v1/sessions: is it there? ──► a session here, asked for: sessions/shell-7/session.json
//!   start_session {kind, mode: "connect"} ─► POST /v1/sessions {"kind"} ──► its id there ──► attached, as above
//!   stop_session {id} ──────► POST /v1/sessions/{far id}/stop ──► then the document here says stopped
//!   remove_session {id, there: "yes"} ─► POST /v1/sessions/{far id}/remove ──► then the document here goes
//! ```
//!
//! Each talks to the server while the tool runs, on the thread that
//! called it, as pairing does (`connect/mod.rs`); a press in the window
//! that reaches one runs on a background thread (`connect/press.rs`).
//! Nothing here starts a terminal: a session attached is only written down
//! as asked for, and the host attaches it when it next looks
//! (`connected.rs`).
//!
//! Every refusal is a sentence the person can act on (`sentence`): which
//! switch is off on the server and how to switch it on there, or that this
//! app is not paired. The server's own sentence is kept for anything else.
//!
//! What is asked for is what the person named, never more: a session by
//! its id, a kind by its name. No folder and no command is ever sent; the
//! server has no route that would take one.

use dry_client::{FarSessions, SavedPairing};
use dry_core::machine::Mode;
use dry_core::remote::{Code, ListedSessions, May, Problem, SessionCard, SessionState};
use dry_core::{Record, Records, plain};

use super::far::{self, Far};
use super::{Session, State, documents};
use crate::store::Store;
use crate::{connect, state};

/// What every tool here says while this app is paired with no server.
pub const NOT_PAIRED: &str = "not paired with a server: pair first, on the server page";

/// Where the server's sessions, as last listed, are kept for the page.
pub const LISTED: &str = "data/far-sessions";

/// Where the one line about the server they are of is kept.
pub const SERVER: &str = "data/far-server";

/// The pairing this app keeps, or the sentence saying there is none.
pub fn paired(store: &dyn Store) -> Result<SavedPairing, String> {
    connect::paired(store)?.ok_or_else(|| NOT_PAIRED.to_string())
}

/// The pairing a far session is reached with: the one this app keeps,
/// while it is with the server the session's document names (by its key's
/// pin). Paired with another server since, or with none, it says so.
pub fn pairing_of(store: &dyn Store, far: &Far) -> Result<SavedPairing, String> {
    match connect::paired(store)? {
        Some(paired) if paired.pin == far.server => Ok(paired),
        Some(other) => Err(format!("not paired with {} any more (this app is paired with {} now): pair with {} again, on the server page", far.name, other.name, far.name)),
        None => Err(format!("not paired with {} any more: pair first, on the server page", far.name)),
    }
}

/// A server's refusal as a sentence the person can act on: which switch
/// is off there and how it is switched on, or that this device is no
/// longer known there. Anything else is the server's own sentence.
pub fn sentence(problem: &Problem) -> String {
    let off = |what: &str, tool: &str| format!("the server has {what} switched off: on the server, allow it on its server page or with `dry call {tool} '{{\"answer\":\"yes\"}}'`");
    match problem.code {
        Code::SeeingOff => off("seeing sessions", "allow_seeing_sessions"),
        Code::TypingOff => off("typing into sessions", "allow_typing"),
        Code::OpeningOff => off("opening sessions", "allow_opening_sessions"),
        Code::NotPaired => "the server no longer knows this device (it was removed there): disconnect, then pair again, on the server page".to_string(),
        _ => problem.error.clone(),
    }
}

/// What this device may do with the server's sessions, in words, with how
/// each switch that is off is switched on there.
pub fn may_words(may: May) -> String {
    let named = [(may.see_sessions, "see them"), (may.type_into_sessions, "type into them"), (may.open_sessions, "open new ones")];
    let allowed: Vec<&str> = named.iter().filter(|(on, _)| *on).map(|(_, what)| *what).collect();
    let mut words = match allowed.as_slice() {
        [] => "This device may do nothing with the sessions there.".to_string(),
        allowed => format!("This device may {}.", list(allowed)),
    };
    let switches = [(may.see_sessions, Code::SeeingOff), (may.type_into_sessions, Code::TypingOff), (may.open_sessions, Code::OpeningOff)];
    for (_, code) in switches.iter().filter(|(on, _)| !*on) {
        let off = sentence(&Problem::new(*code, ""));
        words.push_str(&format!(" But {off}."));
    }
    words
}

/// Words in a row, as a sentence lists them: `a`, `a and b`, `a, b and c`.
fn list(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// How a far session stands, in a word or two.
fn standing(state: &SessionState) -> String {
    match state {
        SessionState::Asked => "starting".to_string(),
        SessionState::Running => "running".to_string(),
        SessionState::Ended(how) => format!("ended {}", how.line()),
        SessionState::Failed(why) => format!("failed: {why}"),
        SessionState::Closed => "closed".to_string(),
    }
}

/// One far session in a line: `shell-1  shell  running  notes`.
fn line(card: &SessionCard) -> String {
    format!("{}  {}  {}  {}", card.id, card.kind, standing(&card.state), card.folder).trim_end().to_string()
}

/// The tool `far_sessions`: the sessions of the server paired with, the
/// kinds it opens, and what this device may do there. The list is kept
/// for the server page too; a refusal empties it, and is kept as the line
/// about the server, so the page never shows a list that is not so.
pub fn far_sessions(store: &dyn Store) -> Result<String, String> {
    let asked = paired(store).and_then(|paired| ask(&paired).map(|(may, listed)| (paired, may, listed)));
    let (paired, may, listed) = match asked {
        Ok(found) => found,
        Err(why) => {
            keep(store, &why, &[])?;
            return Err(why);
        }
    };
    let count = match listed.sessions.len() {
        1 => "1 session".to_string(),
        count => format!("{count} sessions"),
    };
    let about = format!("{} at {}: {count} (it opens: {}). {}", paired.name, paired.to(), listed.kinds.join(", "), may_words(may));
    keep(store, &about, &listed.sessions)?;
    let mut said = vec![about];
    said.extend(listed.sessions.iter().map(line));
    Ok(said.join("\n"))
}

/// Ask the server for its switches and its sessions. With seeing switched
/// off there is no list to give: that is the refusal.
fn ask(paired: &SavedPairing) -> Result<(May, ListedSessions), String> {
    let far = FarSessions::of(paired)?;
    let may = far.may().map_err(|problem| sentence(&problem))?;
    let listed = far.list().map_err(|problem| sentence(&problem))?;
    Ok((may, listed))
}

/// Keep what the page shows of the server's sessions: one line about the
/// server, and a record for each session, by its id there.
fn keep(store: &dyn Store, about: &str, sessions: &[SessionCard]) -> Result<(), String> {
    let server = Record { id: "server".to_string(), values: vec![("state".to_string(), about.to_string())] };
    state::write(store, SERVER, None, &Records { records: vec![server], notes: Vec::new() })?;
    let record = |card: &SessionCard| {
        let about = format!("{}, {}{}", card.kind, standing(&card.state), if card.folder.is_empty() { String::new() } else { format!(", in {}", card.folder) });
        Record { id: card.id.clone(), values: vec![("name".to_string(), card.id.clone()), ("about".to_string(), about)] }
    };
    // (An id that is not one a record can have is left out: a page could not name it.)
    let records = sessions.iter().filter(|card| !card.id.is_empty() && card.id == plain(&card.id)).map(record).collect();
    state::write(store, LISTED, None, &Records { records, notes: Vec::new() })
}

/// The tool `attach_session`: take the session `id` that runs on the
/// server paired with, and keep a session here that shows it. One already
/// kept for it is given back (asked for again when it had ended here), so
/// a session there is never shown twice.
pub fn attach(store: &dyn Store, id: &str) -> Result<Session, String> {
    let paired = paired(store)?;
    let far = FarSessions::of(&paired)?;
    attach_to(store, &paired, &far, id)
}

fn attach_to(store: &dyn Store, paired: &SavedPairing, far: &FarSessions, id: &str) -> Result<Session, String> {
    let listed = far.list().map_err(|problem| sentence(&problem))?;
    let Some(card) = listed.sessions.iter().find(|card| card.id == id) else {
        let there: Vec<&str> = listed.sessions.iter().map(|card| card.id.as_str()).collect();
        let there = if there.is_empty() { "it has none".to_string() } else { format!("it has {}", there.join(", ")) };
        return Err(format!("{id}: no session by that id on {} ({there})", paired.name));
    };
    let names = Far { server: paired.pin.clone(), name: paired.name.clone(), id: card.id.clone() };
    if let Some(known) = attached(store, &names) {
        super::opened(store, &known.id)?;
        return documents::read(store, &known.id);
    }
    // Its id here is this app's own: the kind's name, and a number of ours.
    let kind = Some(plain(&card.kind)).filter(|kind| !kind.is_empty()).unwrap_or_else(|| "session".to_string());
    let number = documents::next_number(store)?;
    let session = Session { id: format!("{kind}-{number}"), number, kind, mode: Mode::Connect, folder: card.folder.clone(), ran: false, run: None, state: State::Asked };
    far::write(store, &session, &names)?;
    Ok(session)
}

/// The session kept here that shows this far one, if there is one.
fn attached(store: &dyn Store, names: &Far) -> Option<Session> {
    let kept = documents::all(store, &mut Vec::new());
    kept.into_iter().find(|session| session.mode == Mode::Connect && far::read(store, &session.id).is_ok_and(|far| far.server == names.server && far.id == names.id))
}

/// `start_session` in the connect mode: ask the server paired with to open
/// a session of this kind, and attach to it. The server decides what a
/// kind runs, and where: a folder named here is refused, not passed on.
pub fn open(store: &dyn Store, kind: &str, folder: Option<&str>) -> Result<Session, String> {
    if folder.map(str::trim).is_some_and(|folder| !folder.is_empty()) {
        return Err("a session on the server starts where the server decides: leave the folder out".to_string());
    }
    let paired = paired(store)?;
    let far = FarSessions::of(&paired)?;
    let opened = far.open(kind.trim()).map_err(|problem| sentence(&problem))?;
    attach_to(store, &paired, &far, &opened.id).map_err(|why| format!("{} was opened on {}, but is not shown here: {why}", opened.id, paired.name))
}

/// Ask the server to stop the far session the session `id` here shows.
/// The server's own words, or why it did not.
pub fn stop(store: &dyn Store, id: &str) -> Result<String, String> {
    let far = far::read(store, id)?;
    let paired = pairing_of(store, &far)?;
    FarSessions::of(&paired)?.stop(&far.id).map_err(|problem| sentence(&problem))
}

/// Ask the server to remove the far session the session `id` here shows.
pub fn remove(store: &dyn Store, id: &str) -> Result<String, String> {
    let far = far::read(store, id)?;
    let paired = pairing_of(store, &far)?;
    FarSessions::of(&paired)?.remove(&far.id).map_err(|problem| sentence(&problem))
}

// (With no server: what is said, and what is refused before anything is
// sent. The tools against a real server are tried in
// `hosting/tests/far.rs`.)
#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Database;
    use dry_core::machine::Ended;

    #[test]
    fn with_no_pairing_every_tool_says_to_pair_first() {
        let store = Database::in_memory();
        assert_eq!(far_sessions(&store), Err(NOT_PAIRED.to_string()));
        assert_eq!(attach(&store, "shell-1").map(|session| session.id), Err(NOT_PAIRED.to_string()));
        assert_eq!(open(&store, "shell", None).map(|session| session.id), Err(NOT_PAIRED.to_string()));
        assert_eq!(NOT_PAIRED, "not paired with a server: pair first, on the server page");
        // The page is told too, and shows no list.
        let server: Records = state::read_or_new(&store, SERVER);
        assert_eq!(server.records, [Record { id: "server".into(), values: vec![("state".into(), NOT_PAIRED.into())] }]);
        assert!(state::read_or_new::<Records>(&store, LISTED).records.is_empty());
        assert!(documents::all(&store, &mut Vec::new()).is_empty(), "nothing is kept of a refusal");
    }

    #[test]
    fn each_switch_that_is_off_is_a_sentence_saying_how_to_switch_it_on_there() {
        let seeing = sentence(&Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server."));
        assert_eq!(seeing, "the server has seeing sessions switched off: on the server, allow it on its server page or with `dry call allow_seeing_sessions '{\"answer\":\"yes\"}'`");
        let typing = sentence(&Problem::new(Code::TypingOff, "…"));
        assert_eq!(typing, "the server has typing into sessions switched off: on the server, allow it on its server page or with `dry call allow_typing '{\"answer\":\"yes\"}'`");
        let opening = sentence(&Problem::new(Code::OpeningOff, "…"));
        assert_eq!(opening, "the server has opening sessions switched off: on the server, allow it on its server page or with `dry call allow_opening_sessions '{\"answer\":\"yes\"}'`");
        assert!(sentence(&Problem::new(Code::NotPaired, "…")).starts_with("the server no longer knows this device"));
        // Anything else is the server's own sentence.
        assert_eq!(sentence(&Problem::new(Code::NotFound, "shell-9: no session by that id")), "shell-9: no session by that id");
    }

    #[test]
    fn what_this_device_may_do_there_is_said_with_each_switch_that_is_off() {
        let all = May { see_sessions: true, type_into_sessions: true, open_sessions: true };
        assert_eq!(may_words(all), "This device may see them, type into them and open new ones.");
        let see = may_words(May { see_sessions: true, ..May::default() });
        assert!(see.starts_with("This device may see them. But the server has typing into sessions switched off: "), "{see}");
        assert!(see.contains("`dry call allow_typing '{\"answer\":\"yes\"}'`") && see.contains("`dry call allow_opening_sessions '{\"answer\":\"yes\"}'`"), "{see}");
        assert!(!see.contains("allow_seeing_sessions"), "{see}");
        assert!(may_words(May::default()).starts_with("This device may do nothing with the sessions there. But the server has seeing sessions switched off"));
    }

    #[test]
    fn a_far_session_is_listed_in_one_line() {
        let card = |state: SessionState| SessionCard { id: "shell-1".into(), kind: "shell".into(), mode: Mode::Native, state, folder: "notes".into(), title: String::new(), columns: 80, lines: 24, version: 1 };
        assert_eq!(line(&card(SessionState::Running)), "shell-1  shell  running  notes");
        assert_eq!(line(&card(SessionState::Ended(Ended::Code(3)))), "shell-1  shell  ended [exit 3]  notes");
        assert_eq!(line(&SessionCard { folder: String::new(), ..card(SessionState::Asked) }), "shell-1  shell  starting");
    }

    #[test]
    fn a_folder_is_never_sent_to_the_server_and_a_session_is_reached_only_with_its_own_servers_pairing() {
        let store = Database::in_memory();
        // Refused before the pairing is even read: nothing was sent.
        assert_eq!(open(&store, "shell", Some("~/notes")).map(|session| session.id), Err("a session on the server starts where the server decides: leave the folder out".to_string()));
        let far = Far { server: "a".repeat(43), name: "Studio Mac".into(), id: "shell-1".into() };
        assert_eq!(pairing_of(&store, &far).map(|paired| paired.name), Err("not paired with Studio Mac any more: pair first, on the server page".to_string()));
        // Paired with another server since: its token is not used for this one.
        let other = SavedPairing { address: "192.168.1.30".into(), port: 8443, pin: "b".repeat(43), token: "t".repeat(64), name: "Den Mac".into() };
        store.write_bytes(connect::PAIRED, &serde_json::to_vec(&other).unwrap()).unwrap();
        let why = pairing_of(&store, &far).map(|paired| paired.name).unwrap_err();
        assert_eq!(why, "not paired with Studio Mac any more (this app is paired with Den Mac now): pair with Studio Mac again, on the server page");
        let same = Far { server: "b".repeat(43), ..far };
        assert_eq!(pairing_of(&store, &same).map(|paired| paired.name), Ok("Den Mac".to_string()));
    }
}
