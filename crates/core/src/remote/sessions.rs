//! Sessions on the wire: the words a server and its clients say about the
//! terminals the server runs. As the rest of `remote`, this only says what
//! the messages are; the server and the clients do the sending.
//!
//! ```text
//!   GET  /v1/sessions                 ──► ListedSessions  every session as a card, and the kinds there are
//!   POST /v1/sessions        OpenAsk  ──► Opened          a new session of a kind: never a command, never a folder
//!   GET  /v1/sessions/{id}/screen     ──► ScreenText      what its screen shows now, as text
//!   GET  /v1/sessions/{id}/output     ──► a stream of `Output`s: its screen, then what its program writes
//!   POST /v1/sessions/{id}/keys  Keys ──► Done            what is typed, at most 48 KB a time
//!   POST /v1/sessions/{id}/size  Size ──► Done
//!   POST /v1/sessions/{id}/stop, /open, /remove   {}  ──► Done
//!
//!   a program on the server's own machine only:
//!   POST /v1/call  CallAsk ──► Done        one of the app's tools, and the host looks at once
//!   POST /v1/wait  WaitAsk ──► Waited      until a session ended, showed a text, or went quiet
//! ```
//!
//! The output stream is server-sent events, read with the same `Reader` as
//! the stream of changes (`stream.rs`):
//!
//! | name     | data                                  | when |
//! |----------|---------------------------------------|------|
//! | `screen` | `Painted`: the bytes that paint it    | first; again when the watcher fell behind, or the screen changed size |
//! | `bytes`  | `Wrote`: what its program wrote since | as it writes, at most 32 KB an event |
//! | `ended`  | `Over`                                | its program ended; the stream ends |
//! | `bye`    | `Problem`                             | the watcher may see it no more; the stream ends |
//!
//! A watcher is a count: `seq` says how many bytes the program had written
//! when the event was made, so a `bytes` event carries the bytes from the
//! `seq` before it up to its own. Written in order to a screen of the size
//! the last `screen` event named, they show what the server's screen shows.
//!
//! Bytes travel as base64 text (`"bHMK"` is `ls` and a line end): a
//! terminal's bytes are not always text, and JSON holds only text.

use super::{Code, Problem};
use crate::machine::{Ended, Mode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::time::Duration;

/// The most bytes one `keys` request types, before they are written as
/// base64. A paste larger than this is sent in parts, in order.
pub const MOST_KEYS: usize = 48 * 1024;

/// The most bytes one `bytes` event carries, before they are written as base64.
pub const MOST_WROTE: usize = 32 * 1024;

/// How many kept lines above the screen a `screen` event paints with it.
pub const KEPT_LINES: usize = 200;

/// The longest a `wait` may be asked to last, in seconds. A longer one is
/// asked again by whoever waits.
pub const MOST_WAIT_SECONDS: f64 = 600.0;

/// What a paired device may do with the server's sessions: the person's
/// three switches, all off until they say otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct May {
    /// List the sessions, read a screen, follow what a program writes.
    #[serde(default)]
    pub see_sessions: bool,
    /// Type into a session, size it and stop it: a shell as the person.
    #[serde(default)]
    pub type_into_sessions: bool,
    /// Open a new session of a kind, or an ended one again.
    #[serde(default)]
    pub open_sessions: bool,
}

/// One session as a card: enough to list it, without its screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionCard {
    /// Its id, such as `shell-3`: what every route names.
    pub id: String,
    /// What runs in it: a session kind's name.
    pub kind: String,
    pub mode: Mode,
    pub state: SessionState,
    /// The folder its program started in. A paired device is told the
    /// folder's own name only, as for an instance; a program on the
    /// server's own machine is told its whole path.
    pub folder: String,
    /// The title its program gave its terminal; empty when it gave none.
    pub title: String,
    /// The size of its screen; 0 by 0 while it has none.
    pub columns: usize,
    pub lines: usize,
    /// Grows each time what its screen shows changed.
    pub version: u64,
}

/// How a session stands.
// (In JSON: `"asked"`, `"running"`, `{"ended":{"code":0}}`,
// `{"ended":"stopped"}`, `{"failed":"..."}`, `"closed"`: as the server keeps
// it in a session's own document.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// Asked for: its program is started when the server next looks.
    Asked,
    /// Its program runs.
    Running,
    /// Its program ended, and how.
    Ended(Ended),
    /// Its program could not be started, and why.
    Failed(String),
    /// The app that ran it was closed, and its terminal with it.
    Closed,
}

/// `GET /v1/sessions`: every session as a card, and the kinds a new one
/// can be of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListedSessions {
    pub sessions: Vec<SessionCard>,
    pub kinds: Vec<String>,
}

/// `POST /v1/sessions`: open a session of this kind. A kind is all that is
/// named: the server knows what program a kind runs, and where.
// (`deny_unknown_fields`: a body that names anything else, a folder or a
// command, is refused, not read past.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenAsk {
    pub kind: String,
}

/// The answer to an `OpenAsk`: what was done, and the new session's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opened {
    pub done: String,
    pub id: String,
}

/// `GET /v1/sessions/{id}/screen`: what a session's screen shows now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenText {
    pub id: String,
    pub columns: usize,
    pub lines: usize,
    /// The screen, a line each, without colours.
    pub text: String,
    /// Whether its program has ended: the screen stays.
    pub ended: bool,
    /// How many bytes its program had written when this was read.
    pub seq: u64,
}

/// `POST /v1/sessions/{id}/keys`: what to type, as base64.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keys {
    #[serde(with = "as_base64")]
    pub bytes: Vec<u8>,
}

/// `POST /v1/sessions/{id}/size`: the room whoever looks has for it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub columns: u16,
    pub lines: u16,
}

/// The data of a `screen` event: bytes that paint the screen as it is
/// (`Screen::repaint`), for a new screen of this size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Painted {
    pub columns: usize,
    pub lines: usize,
    /// How many bytes the program had written when this was painted.
    pub seq: u64,
    #[serde(with = "as_base64")]
    pub repaint: Vec<u8>,
}

/// The data of a `bytes` event: what the program wrote, up to `seq`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wrote {
    pub seq: u64,
    #[serde(with = "as_base64")]
    pub bytes: Vec<u8>,
}

/// The data of an `ended` event: the program ended after `seq` bytes.
/// How it ended is in its card.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Over {
    pub seq: u64,
}

/// One thing the server pushes down `GET /v1/sessions/{id}/output`.
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    Screen(Painted),
    Bytes(Wrote),
    Ended(Over),
    Bye(Problem),
}

impl Output {
    /// Its name on the stream's `event:` line.
    pub fn name(&self) -> &'static str {
        match self {
            Output::Screen(_) => "screen",
            Output::Bytes(_) => "bytes",
            Output::Ended(_) => "ended",
            Output::Bye(_) => "bye",
        }
    }

    /// Its data as JSON, on one line.
    pub fn data(&self) -> Result<String, String> {
        let written = match self {
            Output::Screen(painted) => serde_json::to_string(painted),
            Output::Bytes(wrote) => serde_json::to_string(wrote),
            Output::Ended(over) => serde_json::to_string(over),
            Output::Bye(problem) => serde_json::to_string(problem),
        };
        written.map_err(|problem| format!("The {} event could not be written: {problem}", self.name()))
    }

    /// As it is written into the stream: its name, its data, a blank line.
    pub fn frame(&self) -> String {
        match self.data() {
            Ok(data) => format!("event: {}\ndata: {data}\n\n", self.name()),
            // As for the stream of changes: a comment, which a reader skips.
            Err(problem) => format!(": {problem}\n\n"),
        }
    }

    /// The event with this name and data, as a `Reader` gives them.
    /// `Ok(None)`: a name this version does not know, which a client skips.
    pub fn read(name: &str, data: &str) -> Result<Option<Output>, String> {
        let event = match name {
            "screen" => serde_json::from_str(data).map(Output::Screen),
            "bytes" => serde_json::from_str(data).map(Output::Bytes),
            "ended" => serde_json::from_str(data).map(Output::Ended),
            "bye" => serde_json::from_str(data).map(Output::Bye),
            _ => return Ok(None),
        };
        match event {
            Ok(event) => Ok(Some(event)),
            Err(problem) => Err(format!("The server's {name} event does not read: {problem}")),
        }
    }
}

/// `POST /v1/call`: one of the app's tools by its name, with its arguments.
/// Only a program on the server's own machine may send it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallAsk {
    pub tool: String,
    /// The tool's own arguments; left out, none.
    #[serde(default)]
    pub arguments: serde_json::Value,
}

/// `POST /v1/wait`: wait until something is so of a session or an
/// instance, for at most this many seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitAsk {
    pub id: String,
    pub until: Until,
    pub seconds: f64,
}

/// What a wait waits for.
// (In JSON: `"ended"`, `"reply"`, `{"text":"it-is-42"}`, `{"quiet":1.5}`.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    /// A session's program ended.
    Ended,
    /// An instance's model has answered, and the instance waits for the person.
    Reply,
    /// A session's screen shows this text.
    Text(String),
    /// A session's screen has not changed for this long.
    Quiet(#[serde(with = "as_seconds")] Duration),
}

/// How a wait ended.
// (In JSON the kind is a field: `{"waited":"matched","text":"…"}`,
// `{"waited":"ended","ended":{"code":0}}`, `{"waited":"timed_out"}`.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "waited", rename_all = "snake_case")]
pub enum Waited {
    /// The session's program ended, and how. Also what a wait for a text
    /// or for quiet says of a program that ended first.
    Ended { ended: Ended },
    /// The instance's model answered: its answer.
    Replied { text: String },
    /// The screen shows the text asked for: the whole screen, as text.
    Matched { text: String },
    /// The screen did not change for as long as asked.
    Quiet,
    /// None of it within the time given.
    TimedOut,
}

/// The id, when it is one a session could have: 1 to 40 of `a-z`, `0-9`
/// and `-`, as an instance's. The server checks every id in a path with it.
pub fn session_id(id: &str) -> Result<&str, Problem> {
    let allowed = |letter: u8| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'-';
    if id.is_empty() || id.len() > super::MOST_ID || !id.bytes().all(allowed) {
        return Err(Problem::new(Code::BadRequest, format!("{id} is not a session id: an id is 1 to 40 of a-z, 0-9 and -.")));
    }
    Ok(id)
}

/// Bytes as base64 text in JSON.
// (`serde(with = "as_base64")` on a field: these two functions write and
// read that field, in place of the ones serde would make for a list of numbers.)
mod as_base64 {
    use super::*;

    pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        STANDARD.decode(text.as_bytes()).map_err(|problem| serde::de::Error::custom(format!("not base64: {problem}")))
    }
}

/// A length of time as a number of seconds in JSON: `1.5`.
mod as_seconds {
    use super::*;

    pub fn serialize<S: Serializer>(long: &Duration, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(long.as_secs_f64())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Duration, D::Error> {
        let seconds = f64::deserialize(deserializer)?;
        // (`try_from_secs_f64`: refuses what is no length of time: a
        // number below zero, or one that is not a number at all.)
        Duration::try_from_secs_f64(seconds).map_err(|_| serde::de::Error::custom(format!("{seconds}: not a number of seconds")))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Reader;
    use super::*;

    #[test]
    fn bytes_travel_as_base64_and_what_is_not_base64_is_refused() {
        let keys: Keys = serde_json::from_str(r#"{"bytes":"bHMK"}"#).unwrap();
        assert_eq!(keys.bytes, b"ls\n");
        assert_eq!(serde_json::to_string(&keys).unwrap(), r#"{"bytes":"bHMK"}"#);
        // Not text at all: an escape, and a byte that is no letter.
        let odd = Keys { bytes: vec![0x1b, 0xff, 0x00] };
        assert_eq!(serde_json::from_str::<Keys>(&serde_json::to_string(&odd).unwrap()).unwrap(), odd);
        let refused = serde_json::from_str::<Keys>(r#"{"bytes":"not base64!"}"#).unwrap_err().to_string();
        assert!(refused.starts_with("not base64: "), "{refused}");
    }

    #[test]
    fn opening_names_a_kind_and_a_body_that_names_more_does_not_read() {
        assert_eq!(serde_json::from_str::<OpenAsk>(r#"{"kind":"shell"}"#).unwrap(), OpenAsk { kind: "shell".into() });
        for more in [r#"{"kind":"shell","folder":"/etc"}"#, r#"{"kind":"shell","command":["rm","-rf","/"]}"#, r#"{"kind":"shell","program":"sh"}"#] {
            let refused = serde_json::from_str::<OpenAsk>(more).unwrap_err().to_string();
            assert!(refused.starts_with("unknown field"), "{more}: {refused}");
        }
        // Nor do keys or a size take anything beside their own.
        assert!(serde_json::from_str::<Keys>(r#"{"bytes":"bHMK","terminal":3}"#).is_err());
        assert!(serde_json::from_str::<Size>(r#"{"columns":80,"lines":24,"command":"ls"}"#).is_err());
    }

    #[test]
    fn each_output_event_reads_back_through_the_streams_reader() {
        let events = [
            Output::Screen(Painted { columns: 80, lines: 24, seq: 7, repaint: b"\x1bcabc".to_vec() }),
            Output::Bytes(Wrote { seq: 9, bytes: vec![0xc3, 0xa9] }),
            Output::Ended(Over { seq: 9 }),
            Output::Bye(Problem::new(Code::SeeingOff, "Switched off.")),
        ];
        let text: String = events.iter().map(Output::frame).collect();
        assert!(text.starts_with("event: screen\ndata: {\"columns\":80,\"lines\":24,\"seq\":7,\"repaint\":\"G2NhYmM=\"}\n\n"), "{text}");
        let mut reader = Reader::new();
        let read: Vec<Output> = reader.feed(text.as_bytes()).into_iter().map(|(name, data)| Output::read(&name, &data).unwrap().unwrap()).collect();
        assert_eq!(read, events);
        assert_eq!(Output::read("later", "{}"), Ok(None));
        assert!(Output::read("bytes", "{").unwrap_err().starts_with("The server's bytes event does not read"));
    }

    #[test]
    fn a_wait_is_asked_and_answered_in_plain_json() {
        let ask: WaitAsk = serde_json::from_str(r#"{"id":"shell-3","until":{"text":"it-is-42"},"seconds":5}"#).unwrap();
        assert_eq!(ask, WaitAsk { id: "shell-3".into(), until: Until::Text("it-is-42".into()), seconds: 5.0 });
        let read = |until: &str| serde_json::from_str::<Until>(until);
        assert_eq!(read(r#""ended""#).unwrap(), Until::Ended);
        assert_eq!(read(r#""reply""#).unwrap(), Until::Reply);
        assert_eq!(read(r#"{"quiet":1.5}"#).unwrap(), Until::Quiet(Duration::from_millis(1500)));
        assert!(read(r#"{"quiet":-1}"#).unwrap_err().to_string().contains("not a number of seconds"));
        let written = |waited: Waited| serde_json::to_string(&waited).unwrap();
        assert_eq!(written(Waited::Matched { text: "it-is-42".into() }), r#"{"waited":"matched","text":"it-is-42"}"#);
        assert_eq!(written(Waited::Ended { ended: Ended::Code(0) }), r#"{"waited":"ended","ended":{"code":0}}"#);
        assert_eq!(written(Waited::Replied { text: "Hello.".into() }), r#"{"waited":"replied","text":"Hello."}"#);
        assert_eq!(written(Waited::Quiet), r#"{"waited":"quiet"}"#);
        assert_eq!(written(Waited::TimedOut), r#"{"waited":"timed_out"}"#);
    }

    #[test]
    fn a_card_is_written_as_the_design_names_it_and_every_switch_is_off_until_said() {
        let card = SessionCard { id: "shell-3".into(), kind: "shell".into(), mode: Mode::Native, state: SessionState::Running, folder: "notes".into(), title: "zsh".into(), columns: 80, lines: 24, version: 5 };
        let written = serde_json::to_string(&card).unwrap();
        assert_eq!(written, r#"{"id":"shell-3","kind":"shell","mode":"native","state":"running","folder":"notes","title":"zsh","columns":80,"lines":24,"version":5}"#);
        let ended = SessionCard { state: SessionState::Ended(Ended::Stopped), ..card };
        assert!(serde_json::to_string(&ended).unwrap().contains(r#""state":{"ended":"stopped"}"#));
        assert_eq!(May::default(), May { see_sessions: false, type_into_sessions: false, open_sessions: false });
        assert_eq!(serde_json::from_str::<May>("{}").unwrap(), May::default());
    }

    #[test]
    fn a_session_id_is_one_to_forty_of_the_allowed_letters() {
        assert_eq!(session_id("shell-3"), Ok("shell-3"));
        for bad in ["", "../keys", "Shell-3", "a/b", &"x".repeat(41)] {
            assert_eq!(session_id(bad).unwrap_err().code, Code::BadRequest, "{bad}");
        }
    }
}
