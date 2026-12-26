//! Remote: the words a server and its clients say to each other. A client
//! (a phone, a second copy of the app) sees the Mac's instances and steers
//! them through these messages. This module only says what the messages
//! are; it sends nothing. The server and the clients do the sending.
//!
//! Every route is under `/v1/`, and every body is JSON:
//!
//! | route                           | sends            | gets back        |
//! |---------------------------------|------------------|------------------|
//! | `GET  /v1/hello`                | nothing          | `Hello`          |
//! | `POST /v1/pair`                 | `PairAsk`        | `Paired` (`PairedAs` for a device let in with a grant: `grant.rs`) |
//! | `POST /v1/unpair`               | `{}`             | `Done`           |
//! | `GET  /v1/instances`            | nothing          | `Listed`         |
//! | `GET  /v1/instances/{id}`       | nothing          | `Shown`          |
//! | `GET  /v1/instances/{id}/pictures` | nothing       | a list of `Drawn`, without the bytes |
//! | `GET  /v1/instances/{id}/pictures/{key}` | nothing | `Drawn`          |
//! | `GET  /v1/instances/{id}/artifacts` | nothing      | `Seen`: the texts it keeps in front of itself |
//! | `GET  /v1/events`               | nothing          | a stream of `Event`s (`stream.rs`) |
//! | `POST /v1/instances/{id}/say`   | `Words`          | `Done`           |
//! | `POST /v1/instances/{id}/stop`  | `{}`             | `Done`           |
//! | `POST /v1/instances/{id}/allow` | `Answer`         | `Done`           |
//! | `POST /v1/instances/{id}/again`, the same with `/shorten` | `{}` | `Done` |
//! | `POST /v1/instances`            | `Start`          | `Done`           |
//!
//! The server's sessions (its terminals) have routes of their own, and two
//! more for a program on the server's own machine: `sessions.rs` lists them.
//! Two things only such a program is told are in `local.rs`: the pairing
//! code that is open, and the devices that are paired. What one device may
//! do when the person let it in as their remote control is in `grant.rs`,
//! and what a page without a model of its own asks there in `thinks.rs`.
//!
//! Anything refused comes back with a 4xx or 5xx status and a `Problem`:
//!
//! ```json
//! { "error": "That question is no longer the one waiting.", "code": "stale" }
//! ```
//!
//! Within one `PROTOCOL`, fields, events and codes may be added, never
//! changed, so a client skips what it does not know.
//!
//! (Java: these are records, plus one enum with a method. The server's
//! controllers and the clients' loops use them; nothing here does I/O.)

mod actions;
mod grant;
mod invite;
mod local;
mod mirror;
mod push;
mod sessions;
mod stream;
mod thinks;
mod voice;

pub use actions::{MOST_WAIT, Post, Reply, answered, not_sent, post_for, problem_in, wait_before};
pub use grant::{Grant, PairedAs};
pub use invite::{Invite, Pin, address_checked};
pub use local::{ListedDevices, OpenPairing, PairedDevice, read_out};
pub use mirror::{MOST_NOTES, Mirror};
pub use push::{PushKey, PushTo};
pub use sessions::{
    CallAsk, KEPT_LINES, Keys, ListedSessions, MOST_KEYS, MOST_WAIT_SECONDS, MOST_WROTE, May, OpenAsk, Opened, Output, Over, Painted, ScreenText, SessionCard, SessionState, Size, Until, WaitAsk, Waited,
    Wrote, session_id,
};
pub use thinks::{AllowThinker, THINKS, Thinker, Thinkers};
pub use voice::{Came, HEARD_RATE, HearAsk, HeardThere, Lent, LentModel, MOST_HEARD, SayAsk, VOICE, packed, unpacked};
pub use stream::{MOST_LINE, PING, RETRY, Reader, TOO_LONG, frame};

use crate::engine::wire::Growing;
use crate::instances::{Begin, Shown, Summary};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The version of these messages. A change that is not only an addition
/// makes it 2, and a client that speaks 1 tells the person to update both.
pub const PROTOCOL: u32 = 1;

/// `GET /v1/hello`: who the server is. Needs no token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    /// The server's name, such as `Studio Mac`.
    pub name: String,
    /// Whether the request carried a token the server knows.
    pub paired: bool,
    /// Whether a client may start a new instance.
    pub may_start: bool,
}

/// `POST /v1/pair`: the code the server shows, and this device's name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PairAsk {
    pub code: String,
    pub device: String,
}

/// The answer to a pairing: the token to send from now on, and who paired.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Paired {
    /// 64 hex characters, sent as `authorization: Bearer <token>`.
    pub token: String,
    /// The id the server gave this device, such as `d3`.
    pub device: String,
    /// The server's name.
    pub name: String,
    pub protocol: u32,
}

/// Printed without the token: a printed state must never hand it out.
impl fmt::Debug for Paired {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Paired { device, name, protocol, .. } = self;
        write!(formatter, "Paired {{ token: (not shown), device: {device:?}, name: {name:?}, protocol: {protocol} }}")
    }
}

/// `POST /v1/instances/{id}/say`: what to say.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Words {
    pub words: String,
}

/// `POST /v1/instances/{id}/allow`: the person's yes or no to one call.
/// (Not the engine's `Answer`, which is what a model answered.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// The id of the question the person was shown, as its card's `asks` has it.
    pub call: String,
    pub yes: bool,
}

/// `POST /v1/instances`: start an instance of this engine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub engine: String,
    /// First words to say to it, when given.
    #[serde(default)]
    pub words: Option<String>,
    /// What it is begun with. Only the person's remote control may choose.
    #[serde(flatten)]
    pub begin: Begin,
}

/// What was done, in a sentence: `{"done":"Said."}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Done {
    pub done: String,
}

/// `GET /v1/instances`: every instance as a card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub instances: Vec<Summary>,
    pub may_start: bool,
}

/// Why something was refused: a sentence for the person, and a code for the program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub error: String,
    pub code: Code,
}

impl Problem {
    // (`impl Into<String>`: any text, a `&str` or a `String`, is taken.)
    pub fn new(code: Code, error: impl Into<String>) -> Problem {
        Problem { error: error.into(), code }
    }
}

/// The longest instance id the server takes.
pub const MOST_ID: usize = 40;

/// The id, when it is one an instance could have: 1 to 40 of `a-z`, `0-9`
/// and `-`. The server checks every id in a path with it, and a client
/// checks before sending, since another id would change the path.
pub fn instance_id(id: &str) -> Result<&str, Problem> {
    let allowed = |letter: u8| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'-';
    if id.is_empty() || id.len() > MOST_ID || !id.bytes().all(allowed) {
        return Err(Problem::new(Code::BadRequest, format!("{id} is not an instance id: an id is 1 to 40 of a-z, 0-9 and -.")));
    }
    Ok(id)
}

/// What a client says to a server that speaks another protocol.
pub fn other_protocol(theirs: u32) -> String {
    format!("The server speaks protocol {theirs}, and this app speaks {PROTOCOL}: update both.")
}

/// What kind of refusal a `Problem` is. In JSON: `"bad_request"`, `"not_paired"`, …
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    /// A body that does not read, or a bad id.
    BadRequest,
    /// No token, an unknown one, or a removed device.
    NotPaired,
    /// A code that is not the open one.
    WrongCode,
    /// No code is open, it ran out, or it was used already.
    CodeGone,
    /// The request came from a page of another site.
    OriginRefused,
    /// Starting an instance while the server's switch is off.
    StartOff,
    /// Answering a question while the server's switch for that is off.
    /// (Added within protocol 1: an older client reads it as `Unknown`,
    /// and goes by its status, 403.)
    AnswerOff,
    /// Listing the sessions, reading a screen or following one while the
    /// server's switch for seeing them is off. (This and the three below
    /// were added within protocol 1, as `AnswerOff` was.)
    SeeingOff,
    /// Typing into a session, sizing it, stopping or removing it while the
    /// server's switch for typing is off.
    TypingOff,
    /// Opening a session while the server's switch for opening is off.
    OpeningOff,
    /// Anything that changes something, from a device the person let in to
    /// watch only (`grant.rs`). (This and the one below were added within
    /// protocol 1, as `AnswerOff` was.)
    WatchOnly,
    /// Something done with all the person's rights here, from a device that is
    /// not the remote control.
    ControlOnly,
    /// A request that names a host which is not one of the server's own
    /// names for itself: a page whose site was renamed to point at it.
    HostRefused,
    /// A tool called by a program on the server's own machine refused, in
    /// its own sentence.
    Refused,
    /// No instance has that id.
    NotFound,
    /// The instance cannot take that now (the engine's own sentence says why).
    NotNow,
    /// A yes or no to a question that is no longer the one waiting.
    Stale,
    /// A body over 64 KB.
    TooLarge,
    /// A body that did not arrive in time.
    TooSlow,
    /// The server went wrong.
    Internal,
    /// A code from a newer server that this version does not know.
    // (`serde(other)`: any code not listed above reads as this one.)
    #[serde(other)]
    Unknown,
}

impl Code {
    /// The HTTP status a refusal of this kind is sent with. A code this
    /// version does not know is never sent, only read; it counts as the
    /// server going wrong.
    pub fn status(&self) -> u16 {
        match self {
            Code::BadRequest => 400,
            Code::NotPaired | Code::WrongCode => 401,
            Code::OriginRefused | Code::StartOff | Code::AnswerOff | Code::SeeingOff | Code::TypingOff | Code::OpeningOff | Code::WatchOnly | Code::ControlOnly | Code::HostRefused => 403,
            Code::NotFound => 404,
            Code::NotNow | Code::Stale | Code::Refused => 409,
            Code::CodeGone => 410,
            Code::TooSlow => 408,
            Code::TooLarge => 413,
            Code::Internal | Code::Unknown => 500,
        }
    }
}

/// One change the server pushes down `GET /v1/events`. On the wire it is
/// its `name()` and its data as JSON (see `stream.rs`):
///
/// | name       | data                                   | when |
/// |------------|----------------------------------------|------|
/// | `hello`    | `Welcome`: every instance, whole       | first, on every connect |
/// | `instance` | `Shown`: one instance, whole           | its version grew |
/// | `growing`  | `Growth`: `{"id":"i1","growing":{…}}`  | its model wrote more; `null` when it is done |
/// | `gone`     | `Gone`: `{"id":"i2"}`                  | it was removed |
/// | `session`  | `SessionCard`: one session's card      | it is new, or its card changed (its `version` alone does not count) |
/// | `session_gone` | `Gone`: `{"id":"shell-3"}`         | it was removed |
/// | `bye`      | `Problem`                              | this device was removed; the stream ends |
///
/// `growing` was added within protocol 1: an older client does not know the
/// name and skips it (`read` gives `None`), and sees each answer when it is whole.
/// So were `session` and `session_gone`, sent only while the device may see
/// the server's sessions.
// (Each kind holds one struct, so its data is that struct written as JSON.)
// (`allow`: the checker warns that a `Shown` is far larger than a `Gone`. An
// event lives only from the stream to the mirror, so the room does not matter.)
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Hello(Welcome),
    Instance(Shown),
    Growing(Growth),
    Gone(Gone),
    Session(SessionCard),
    SessionGone(Gone),
    /// A mission that works on the server's machine, whole, as its record is. (Added within protocol 1, with the
    /// one below: an older client skips a name it does not know.)
    Mission(serde_json::Value),
    MissionGone(Gone),
    Bye(Problem),
}

/// The data of a `hello` event: the whole picture, so a client that
/// connects again replaces what it had and misses nothing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Welcome {
    pub protocol: u32,
    pub name: String,
    pub may_start: bool,
    pub instances: Vec<Shown>,
    /// The server's sessions, as cards: none while this device may not see
    /// them. (This and `may` were added within protocol 1: a hello from an
    /// older server reads as no sessions and every switch off.)
    #[serde(default)]
    pub sessions: Vec<SessionCard>,
    /// What this device may do with the server's sessions.
    #[serde(default)]
    pub may: May,
}

/// The data of a `growing` event: the answer an instance's model is
/// writing, as far as it has come, all of it and not only what is new, so a
/// client that missed one has lost nothing. `None`: it writes no more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Growth {
    pub id: String,
    pub growing: Option<Growing>,
}

/// The data of a `gone` event: the id of the instance removed. Also of a
/// `session_gone` event: the id of the session removed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    pub id: String,
}

impl Event {
    /// Its name on the stream's `event:` line.
    pub fn name(&self) -> &'static str {
        match self {
            Event::Hello(_) => "hello",
            Event::Instance(_) => "instance",
            Event::Growing(_) => "growing",
            Event::Gone(_) => "gone",
            Event::Session(_) => "session",
            Event::SessionGone(_) => "session_gone",
            Event::Mission(_) => "mission",
            Event::MissionGone(_) => "mission_gone",
            Event::Bye(_) => "bye",
        }
    }

    /// Its data as JSON, on one line.
    pub fn data(&self) -> Result<String, String> {
        let written = match self {
            Event::Hello(welcome) => serde_json::to_string(welcome),
            Event::Instance(shown) => serde_json::to_string(shown),
            Event::Growing(growth) => serde_json::to_string(growth),
            Event::Gone(gone) | Event::SessionGone(gone) | Event::MissionGone(gone) => serde_json::to_string(gone),
            Event::Mission(mission) => serde_json::to_string(mission),
            Event::Session(card) => serde_json::to_string(card),
            Event::Bye(problem) => serde_json::to_string(problem),
        };
        written.map_err(|problem| format!("The {} event could not be written: {problem}", self.name()))
    }

    /// The event with this name and data. `Ok(None)`: a name this version
    /// does not know, which a client skips. `Err`: a known name whose data
    /// does not read, or what the reader dropped as too long (`TOO_LONG`).
    pub fn read(name: &str, data: &str) -> Result<Option<Event>, String> {
        let event = match name {
            "hello" => serde_json::from_str(data).map(Event::Hello),
            "instance" => serde_json::from_str(data).map(Event::Instance),
            "growing" => serde_json::from_str(data).map(Event::Growing),
            "gone" => serde_json::from_str(data).map(Event::Gone),
            "session" => serde_json::from_str(data).map(Event::Session),
            "session_gone" => serde_json::from_str(data).map(Event::SessionGone),
            "mission" => serde_json::from_str(data).map(Event::Mission),
            "mission_gone" => serde_json::from_str(data).map(Event::MissionGone),
            "bye" => serde_json::from_str(data).map(Event::Bye),
            // The reader dropped something too long; its data says what.
            TOO_LONG => return Err(data.to_string()),
            _ => return Ok(None),
        };
        match event {
            Ok(event) => Ok(Some(event)),
            Err(problem) => Err(format!("The server's {name} event does not read: {problem}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_code_has_its_http_status() {
        let all = [
            (Code::BadRequest, 400),
            (Code::NotPaired, 401),
            (Code::WrongCode, 401),
            (Code::CodeGone, 410),
            (Code::OriginRefused, 403),
            (Code::StartOff, 403),
            (Code::AnswerOff, 403),
            (Code::SeeingOff, 403),
            (Code::TypingOff, 403),
            (Code::OpeningOff, 403),
            (Code::Refused, 409),
            (Code::NotFound, 404),
            (Code::NotNow, 409),
            (Code::Stale, 409),
            (Code::TooSlow, 408),
            (Code::TooLarge, 413),
            (Code::Internal, 500),
            (Code::Unknown, 500),
        ];
        for (code, status) in all {
            assert_eq!(code.status(), status, "{code:?}");
        }
    }

    #[test]
    fn the_two_codes_added_for_the_remote_control_are_forbidden_and_read_by_name() {
        for (code, name) in [(Code::WatchOnly, "watch_only"), (Code::ControlOnly, "control_only"), (Code::HostRefused, "host_refused")] {
            assert_eq!(code.status(), 403, "{code:?}");
            let problem: Problem = serde_json::from_str(&format!(r#"{{"error":"No.","code":"{name}"}}"#)).unwrap();
            assert_eq!(problem.code, code);
            assert_eq!(serde_json::to_value(code).unwrap(), name);
        }
    }

    #[test]
    fn a_problem_reads_its_code_in_snake_case_and_an_unknown_code_as_unknown() {
        let problem: Problem = serde_json::from_str(r#"{"error":"Gone.","code":"not_paired"}"#).unwrap();
        assert_eq!(problem, Problem::new(Code::NotPaired, "Gone."));
        let newer: Problem = serde_json::from_str(r#"{"error":"Busy.","code":"too_busy"}"#).unwrap();
        assert_eq!(newer.code, Code::Unknown);
    }

    #[test]
    fn an_event_reads_back_from_its_name_and_data() {
        let event = Event::Gone(Gone { id: "i2".into() });
        let data = event.data().unwrap();
        assert_eq!(data, r#"{"id":"i2"}"#);
        assert_eq!(Event::read(event.name(), &data), Ok(Some(event)));
    }

    #[test]
    fn a_growing_answer_and_its_end_read_back() {
        let growing = Growing { words: "So far".into(), ..Growing::default() };
        let event = Event::Growing(Growth { id: "i1".into(), growing: Some(growing) });
        assert_eq!(Event::read("growing", &event.data().unwrap()), Ok(Some(event)));
        let over = Event::Growing(Growth { id: "i1".into(), growing: None });
        assert_eq!(over.data().unwrap(), r#"{"id":"i1","growing":null}"#);
        assert_eq!(Event::read("growing", r#"{"id":"i1","growing":null}"#), Ok(Some(over)));
    }

    #[test]
    fn an_unknown_event_is_skipped_and_bad_data_is_a_sentence() {
        assert_eq!(Event::read("tail", "{}"), Ok(None));
        let problem = Event::read("gone", "{").unwrap_err();
        assert!(problem.starts_with("The server's gone event does not read"), "{problem}");
    }

    #[test]
    fn an_id_is_one_to_forty_of_the_allowed_letters() {
        assert_eq!(instance_id("i1-b"), Ok("i1-b"));
        for bad in ["", "../pair", "I1", "a/b", &"x".repeat(MOST_ID + 1)] {
            assert_eq!(instance_id(bad).unwrap_err().code, Code::BadRequest, "{bad}");
        }
    }

    #[test]
    fn the_paired_token_is_never_printed() {
        let paired = Paired { token: "secret".into(), device: "d1".into(), name: "Studio Mac".into(), protocol: PROTOCOL };
        let printed = format!("{paired:?}");
        assert!(!printed.contains("secret"), "{printed}");
        assert!(printed.contains("token: (not shown)"), "{printed}");
    }

    /// `Welcome` as it was before there were sessions: what a client
    /// built then reads a hello into.
    #[derive(Debug, PartialEq, Deserialize)]
    struct WelcomeAsItWas {
        protocol: u32,
        name: String,
        may_start: bool,
        instances: Vec<Shown>,
    }

    #[test]
    fn an_older_client_reads_a_hello_with_sessions_and_this_one_reads_an_older_servers() {
        let card = SessionCard { id: "shell-3".into(), kind: "shell".into(), mode: crate::machine::Mode::Native, state: SessionState::Running, folder: "notes".into(), title: String::new(), columns: 80, lines: 24, version: 5 };
        let may = May { see_sessions: true, type_into_sessions: false, open_sessions: false };
        let now = Welcome { protocol: PROTOCOL, name: "Studio Mac".into(), may_start: true, instances: vec![crate::instances::fixture::asking()], sessions: vec![card], may };
        let sent = Event::Hello(now.clone()).data().unwrap();
        // The older client: the fields it knows, and the rest passed over.
        let as_it_was: WelcomeAsItWas = serde_json::from_str(&sent).unwrap();
        assert_eq!(as_it_was, WelcomeAsItWas { protocol: PROTOCOL, name: "Studio Mac".into(), may_start: true, instances: now.instances.clone() });
        // An older server's hello: no session, and nothing may be done with any.
        let older = r#"{"protocol":1,"name":"Studio Mac","may_start":true,"instances":[]}"#;
        let Ok(Some(Event::Hello(read))) = Event::read("hello", older) else { panic!("an older hello does not read") };
        assert_eq!((read.sessions, read.may), (Vec::new(), May::default()));
        // The new events are events like the others; an older client's
        // `read` knows neither name, and skips them (`Ok(None)`).
        let session = Event::Session(now.sessions[0].clone());
        assert_eq!(Event::read(session.name(), &session.data().unwrap()), Ok(Some(session)));
        let gone = Event::SessionGone(Gone { id: "shell-3".into() });
        assert_eq!((gone.name(), gone.data().unwrap().as_str()), ("session_gone", r#"{"id":"shell-3"}"#));
        assert_eq!(Event::read("session_gone", r#"{"id":"shell-3"}"#), Ok(Some(gone)));
        // A code added for the sessions reads by its name here, and as
        // unknown to one who does not know it.
        let off: Problem = serde_json::from_str(r#"{"error":"Off.","code":"typing_off"}"#).unwrap();
        assert_eq!(off.code, Code::TypingOff);
    }

    #[test]
    fn a_start_without_words_reads() {
        let start: Start = serde_json::from_str(r#"{"engine":"helper"}"#).unwrap();
        assert_eq!(start, Start { engine: "helper".into(), words: None, begin: Begin::default() });
    }
}
