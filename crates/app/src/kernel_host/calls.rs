//! The words between the app and its hidden page: what the page is told to
//! do, and what it says back. Text both ways, so nothing here knows of a
//! web view, and a test reads and writes it as it is.
//!
//! ```text
//!   the app ── Call ──► script ──► "dryHost.open(\"shell-1\",4,80,24)"      (run in the page)
//!   the page ── JSON text ──► read ──► Said::Wrote { id, opening, bytes }   (the page's one message handler)
//! ```
//!
//! | the page is told | as | it answers with |
//! |---|---|---|
//! | `Open`   | `dryHost.open(id, opening, columns, lines)` | `opened` or `failed`, then `wrote` and at last `ended` |
//! | `Type`   | `dryHost.type(id, base64)`                  | nothing |
//! | `Resize` | `dryHost.resize(id, columns, lines)`        | nothing |
//! | `Stop`   | `dryHost.stop(id)`                          | `stopped`, once its machine has written what it held to its disk, and ended |
//! | `Ask`    | `dryHost.ask(asked, what, [given…])`        | `answer`, with the text or the problem |
//! | `Net`    | `dryHost.net(what, number, more)`           | nothing: it is itself an answer to the guest (below) |
//!
//! A machine whose network is on has its lookups and connections carried
//! by the app (`relay.rs`), since a page opens no connection of its own.
//! The page says what the guest wants (`FromGuest`: `{"net":"connect",…}`),
//! and the app says what came of it (`ToGuest`: `dryHost.net("connected",…)`).
//! A connection's number is the page's own, and holds its view's number,
//! so a later page is never told of an earlier page's connection.
//!
//! Bytes travel as base64 text: a message from a page to the app carries
//! text, numbers and lists, and no bytes as they are.
//!
//! The opening. An id's terminal can be opened, stopped and opened again
//! within a moment, and the page answers each a moment later. So every
//! open has a number of its own, and each answer says which open it is of:
//! an answer of an earlier open is then not taken for the one that runs.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::json;

/// One thing the page is told to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    /// Open a terminal for `id` in its Linux machine, booted now when it
    /// has none: a login shell, at this size. A machine booted now is
    /// equipped as `machine` says: with a network or none, and the disk it
    /// keeps its changes on. `profile` is what the shell reads as it
    /// starts (`prompt.rs`).
    Open { id: String, opening: u64, columns: u16, lines: u16, machine: Equipped, profile: String },
    /// What was typed, for the shell of `id`, in order.
    Type { id: String, bytes: Vec<u8> },
    /// The window has room for this many columns and lines now.
    Resize { id: String, columns: u16, lines: u16 },
    /// Close the terminal of `id` and stop its machine.
    Stop { id: String },
    /// Call one of the page's own functions that answer with text
    /// (`kernels`, `stats`, `run`), and say what came, under `asked`.
    Ask { asked: u64, what: &'static str, given: Vec<String> },
    /// What came of something a guest asked of the network (`relay.rs`).
    Net(ToGuest),
    /// Nothing more is asked of the page for now: when no machine runs in
    /// it, it is let go of. Told after an ask that made a page for itself
    /// alone (`disks`, `forget`).
    Rest,
}

/// How a machine is equipped when it boots: what its session's document
/// says (`sessions/machine.rs`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipped {
    /// Whether it has a network at all. The app still decides each
    /// connection (`relay.rs`); with none, the machine has nothing to ask with.
    pub network: bool,
    /// The name of the disk it keeps its changes on. Empty: none, and its
    /// changes are in its memory only.
    pub disk: String,
}

/// What the app tells the page of a guest's network.
#[derive(Clone, Debug, PartialEq)]
pub enum ToGuest {
    /// The lookup `asked` found this address, or nothing.
    Looked { asked: u64, address: Option<String> },
    /// The connection is open.
    Connected { connection: u64 },
    /// These bytes came from the far side.
    Data { connection: u64, bytes: Vec<u8> },
    /// This many of the guest's bytes have left for the far side.
    Sent { connection: u64, count: usize },
    /// The far side has sent its last.
    Ended { connection: u64 },
    /// The connection is over: refused, failed (`why`), or closed.
    Closed { connection: u64, why: Option<String> },
}

/// What the page says a guest wants of the network.
#[derive(Clone, Debug, PartialEq)]
pub enum FromGuest {
    /// The address of this name.
    Lookup { machine: String, asked: u64, name: String },
    /// A connection to this address and port.
    Connect { machine: String, connection: u64, host: String, port: u16 },
    /// These bytes, for the far side.
    Send { connection: u64, bytes: Vec<u8> },
    /// The guest has sent its last.
    End { connection: u64 },
    /// The guest dropped the connection.
    Close { connection: u64 },
    /// The guest took this many of the bytes it was given: as many more may come.
    Took { connection: u64, count: usize },
}

impl Call {
    /// The JavaScript that does it, run in the page.
    // (`json!` writes each value as JSON, which is JavaScript too: a text
    // is quoted and escaped, so nothing in an id or a command is read as code.)
    pub fn script(&self) -> String {
        match self {
            Call::Open { id, opening, columns, lines, machine, profile } => format!("dryHost.open({},{opening},{columns},{lines},{},{},{})", json!(id), machine.network, json!(machine.disk), json!(profile)),
            Call::Type { id, bytes } => format!("dryHost.type({},{})", json!(id), json!(STANDARD.encode(bytes))),
            Call::Resize { id, columns, lines } => format!("dryHost.resize({},{columns},{lines})", json!(id)),
            Call::Stop { id } => format!("dryHost.stop({})", json!(id)),
            Call::Ask { asked, what, given } => format!("dryHost.ask({asked},{},{})", json!(what), json!(given)),
            Call::Rest => "void 0".to_string(),
            Call::Net(ToGuest::Looked { asked, address }) => format!("dryHost.net(\"looked\",{asked},{})", json!(address)),
            Call::Net(ToGuest::Connected { connection }) => format!("dryHost.net(\"connected\",{connection})"),
            Call::Net(ToGuest::Data { connection, bytes }) => format!("dryHost.net(\"data\",{connection},{})", json!(STANDARD.encode(bytes))),
            Call::Net(ToGuest::Sent { connection, count }) => format!("dryHost.net(\"sent\",{connection},{count})"),
            Call::Net(ToGuest::Ended { connection }) => format!("dryHost.net(\"ended\",{connection})"),
            Call::Net(ToGuest::Closed { connection, why }) => format!("dryHost.net(\"closed\",{connection},{})", json!(why)),
        }
    }

    /// Whether it needs a Linux machine, so the page is made for it when
    /// there is none yet. The others only reach what a page already runs:
    /// with no page there is nothing to type into, stop or list. (The
    /// disks a page keeps outlive it, so asking after them needs a page.)
    pub fn needs_a_machine(&self) -> bool {
        matches!(self, Call::Open { .. } | Call::Ask { what: "run" | "equip" | "disks" | "forget", .. })
    }
}

/// One thing the page said, or that happened to it.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// The page is loaded, and takes calls: the page of the view with
    /// this number (`webview.rs` gives each view it makes one).
    Ready { view: u64 },
    /// The shell of this open runs.
    Opened { id: String, opening: u64 },
    /// This open came to nothing, and why.
    Failed { id: String, opening: u64, why: String },
    /// The shell wrote these bytes.
    Wrote { id: String, opening: u64, bytes: Vec<u8> },
    /// The shell ended by itself: the machine's own word for how
    /// (`sessions::embedded::ended` reads it), and the number with it.
    Ended { id: String, opening: u64, how: String, number: i32 },
    /// The machine of `id` has stopped, in the page of the view with this
    /// number: what it held is on its disk by now.
    Stopped { id: String, view: u64 },
    /// What an `Ask` came to.
    Answer { asked: u64, came: Result<String, String> },
    /// A guest wants something of the network.
    Net(FromGuest),
    /// Something went wrong inside the page: said to the person, and no more.
    Problem(String),
    /// The page is gone, with every machine in it, and why. Not said by
    /// the page: by the web view, when its process ended or the page could
    /// not be loaded.
    Lost(String),
}

/// A message as the page writes it: one JSON object, with the fields of
/// one of the things above.
#[derive(Deserialize)]
struct Message {
    ready: Option<bool>,
    #[serde(default)]
    view: u64,
    opened: Option<String>,
    failed: Option<String>,
    wrote: Option<String>,
    ended: Option<String>,
    stopped: Option<String>,
    answer: Option<u64>,
    problem: Option<String>,
    #[serde(default)]
    opening: u64,
    #[serde(default)]
    why: String,
    #[serde(default)]
    bytes: String,
    #[serde(default)]
    how: String,
    #[serde(default)]
    number: i32,
    text: Option<String>,
    /// What a guest wants of the network: `lookup`, `connect`, `send`,
    /// `end`, `close`, `took`; then what goes with each.
    net: Option<String>,
    #[serde(default)]
    machine: String,
    #[serde(default)]
    asked: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    connection: u64,
    #[serde(default)]
    host: String,
    #[serde(default)]
    port: u16,
    #[serde(default)]
    count: usize,
}

/// What the page said, from its message's text.
pub fn read(text: &str) -> Result<Said, String> {
    let message: Message = serde_json::from_str(text).map_err(|problem| format!("a message of the page could not be read: {problem}"))?;
    let opening = message.opening;
    if message.ready == Some(true) {
        return Ok(Said::Ready { view: message.view });
    }
    if let Some(what) = message.net {
        let connection = message.connection;
        return Ok(Said::Net(match what.as_str() {
            "lookup" => FromGuest::Lookup { machine: message.machine, asked: message.asked, name: message.name },
            "connect" => FromGuest::Connect { machine: message.machine, connection, host: message.host, port: message.port },
            "send" => FromGuest::Send { connection, bytes: STANDARD.decode(&message.bytes).map_err(|problem| format!("what a guest sent could not be read: {problem}"))? },
            "end" => FromGuest::End { connection },
            "close" => FromGuest::Close { connection },
            "took" => FromGuest::Took { connection, count: message.count },
            _ => return Err(format!("a message of the page says nothing known: {text}")),
        }));
    }
    if let Some(id) = message.opened {
        return Ok(Said::Opened { id, opening });
    }
    if let Some(id) = message.failed {
        return Ok(Said::Failed { id, opening, why: message.why });
    }
    if let Some(id) = message.wrote {
        let bytes = STANDARD.decode(&message.bytes).map_err(|problem| format!("{id}: what its shell wrote could not be read: {problem}"))?;
        return Ok(Said::Wrote { id, opening, bytes });
    }
    if let Some(id) = message.stopped {
        return Ok(Said::Stopped { id, view: message.view });
    }
    if let Some(id) = message.ended {
        return Ok(Said::Ended { id, opening, how: message.how, number: message.number });
    }
    if let Some(asked) = message.answer {
        // An answer with no text is one that went wrong, and says how.
        let came = message.text.ok_or(message.problem.unwrap_or_else(|| "the page gave back no text".to_string()));
        return Ok(Said::Answer { asked, came });
    }
    match message.problem {
        Some(problem) => Ok(Said::Problem(problem)),
        None => Err(format!("a message of the page says nothing known: {text}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_call_is_one_line_of_javascript_and_no_text_in_it_is_read_as_code() {
        assert_eq!(Call::Open { id: "shell-1".into(), opening: 4, columns: 80, lines: 24, machine: Equipped::default(), profile: "PS1='\\w'\n".into() }.script(), r#"dryHost.open("shell-1",4,80,24,false,"","PS1='\\w'\n")"#);
        let equipped = Equipped { network: true, disk: "dry-shell-1-\"x".into() };
        assert_eq!(Call::Open { id: "shell-1".into(), opening: 5, columns: 80, lines: 24, machine: equipped, profile: String::new() }.script(), r#"dryHost.open("shell-1",5,80,24,true,"dry-shell-1-\"x","")"#);
        assert_eq!(Call::Type { id: "shell-1".into(), bytes: b"ls\r".to_vec() }.script(), r#"dryHost.type("shell-1","bHMN")"#);
        assert_eq!(Call::Resize { id: "shell-1".into(), columns: 100, lines: 30 }.script(), r#"dryHost.resize("shell-1",100,30)"#);
        assert_eq!(Call::Stop { id: "shell-1".into() }.script(), r#"dryHost.stop("shell-1")"#);
        assert_eq!(Call::Ask { asked: 7, what: "kernels", given: Vec::new() }.script(), r#"dryHost.ask(7,"kernels",[])"#);
        // A quote, a backslash and a line end stay inside their text.
        let odd = Call::Ask { asked: 8, what: "run", given: vec!["a\");alert(1);(\"".into(), "{\"command\":\"echo \\\\ \n\"}".into()] };
        assert_eq!(odd.script(), r#"dryHost.ask(8,"run",["a\");alert(1);(\"","{\"command\":\"echo \\\\ \n\"}"])"#);
        assert_eq!(Call::Stop { id: "it's\"; x".into() }.script(), r#"dryHost.stop("it's\"; x")"#);
    }

    #[test]
    fn only_what_needs_a_machine_makes_the_page() {
        assert!(Call::Open { id: "a".into(), opening: 1, columns: 80, lines: 24, machine: Equipped::default(), profile: String::new() }.needs_a_machine());
        for what in ["equip", "disks", "forget"] {
            assert!(Call::Ask { asked: 1, what, given: Vec::new() }.needs_a_machine(), "{what}");
        }
        assert!(!Call::Net(ToGuest::Connected { connection: 1 }).needs_a_machine());
        assert!(Call::Ask { asked: 1, what: "run", given: Vec::new() }.needs_a_machine());
        assert!(!Call::Ask { asked: 1, what: "kernels", given: Vec::new() }.needs_a_machine());
        assert!(!Call::Stop { id: "a".into() }.needs_a_machine());
        assert!(!Call::Type { id: "a".into(), bytes: Vec::new() }.needs_a_machine());
    }

    #[test]
    fn what_the_page_says_is_read_from_its_json() {
        assert_eq!(read(r#"{"ready":true,"view":3}"#), Ok(Said::Ready { view: 3 }));
        assert_eq!(read(r#"{"opened":"shell-1","opening":4}"#), Ok(Said::Opened { id: "shell-1".into(), opening: 4 }));
        assert_eq!(read(r#"{"failed":"shell-1","opening":4,"why":"no image"}"#), Ok(Said::Failed { id: "shell-1".into(), opening: 4, why: "no image".into() }));
        assert_eq!(read(r#"{"wrote":"shell-1","opening":4,"bytes":"JCBscw0K"}"#), Ok(Said::Wrote { id: "shell-1".into(), opening: 4, bytes: b"$ ls\r\n".to_vec() }));
        assert_eq!(read(r#"{"ended":"shell-1","opening":4,"how":"exit","number":7}"#), Ok(Said::Ended { id: "shell-1".into(), opening: 4, how: "exit".into(), number: 7 }));
        assert_eq!(read(r#"{"stopped":"shell-1","view":3}"#), Ok(Said::Stopped { id: "shell-1".into(), view: 3 }));
        assert_eq!(read(r#"{"answer":7,"text":"[]"}"#), Ok(Said::Answer { asked: 7, came: Ok("[]".into()) }));
        assert_eq!(read(r#"{"answer":7,"problem":"no such tool"}"#), Ok(Said::Answer { asked: 7, came: Err("no such tool".into()) }));
        assert_eq!(read(r#"{"problem":"a script failed"}"#), Ok(Said::Problem("a script failed".into())));
    }

    #[test]
    fn what_a_guest_wants_of_the_network_is_read_and_what_came_of_it_is_one_line() {
        assert_eq!(read(r#"{"net":"lookup","machine":"shell-1","asked":3,"name":"pypi.org"}"#), Ok(Said::Net(FromGuest::Lookup { machine: "shell-1".into(), asked: 3, name: "pypi.org".into() })));
        assert_eq!(
            read(r#"{"net":"connect","machine":"shell-1","connection":4294967297,"host":"198.18.0.1","port":443}"#),
            Ok(Said::Net(FromGuest::Connect { machine: "shell-1".into(), connection: 4294967297, host: "198.18.0.1".into(), port: 443 }))
        );
        assert_eq!(read(r#"{"net":"send","connection":7,"bytes":"aGk="}"#), Ok(Said::Net(FromGuest::Send { connection: 7, bytes: b"hi".to_vec() })));
        assert_eq!(read(r#"{"net":"end","connection":7}"#), Ok(Said::Net(FromGuest::End { connection: 7 })));
        assert_eq!(read(r#"{"net":"close","connection":7}"#), Ok(Said::Net(FromGuest::Close { connection: 7 })));
        assert_eq!(read(r#"{"net":"took","connection":7,"count":4096}"#), Ok(Said::Net(FromGuest::Took { connection: 7, count: 4096 })));
        assert!(read(r#"{"net":"listen","connection":7}"#).is_err());
        assert!(read(r#"{"net":"send","connection":7,"bytes":"***"}"#).is_err());
        // A port that is no port is no message at all.
        assert!(read(r#"{"net":"connect","machine":"a","connection":1,"host":"x","port":70000}"#).is_err());

        assert_eq!(Call::Net(ToGuest::Looked { asked: 3, address: Some("198.18.0.1".into()) }).script(), r#"dryHost.net("looked",3,"198.18.0.1")"#);
        assert_eq!(Call::Net(ToGuest::Looked { asked: 3, address: None }).script(), r#"dryHost.net("looked",3,null)"#);
        assert_eq!(Call::Net(ToGuest::Connected { connection: 7 }).script(), r#"dryHost.net("connected",7)"#);
        assert_eq!(Call::Net(ToGuest::Data { connection: 7, bytes: b"hi".to_vec() }).script(), r#"dryHost.net("data",7,"aGk=")"#);
        assert_eq!(Call::Net(ToGuest::Sent { connection: 7, count: 2 }).script(), r#"dryHost.net("sent",7,2)"#);
        assert_eq!(Call::Net(ToGuest::Ended { connection: 7 }).script(), r#"dryHost.net("ended",7)"#);
        assert_eq!(Call::Net(ToGuest::Closed { connection: 7, why: None }).script(), r#"dryHost.net("closed",7,null)"#);
        assert_eq!(Call::Net(ToGuest::Closed { connection: 7, why: Some("it\"s; x".into()) }).script(), r#"dryHost.net("closed",7,"it\"s; x")"#);
    }

    #[test]
    fn a_message_that_cannot_be_read_says_so() {
        assert!(read("not json").unwrap_err().starts_with("a message of the page could not be read: "));
        assert!(read(r#"{"wrote":"shell-1","bytes":"***"}"#).unwrap_err().starts_with("shell-1: what its shell wrote could not be read: "));
        assert_eq!(read("{}"), Err("a message of the page says nothing known: {}".to_string()));
    }
}
