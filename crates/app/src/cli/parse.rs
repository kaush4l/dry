//! Parse: the words after `dry`, read as one command. Nothing is done
//! here and no host is asked: words in, a `Command` out, or the sentence
//! that says what is wrong with them.
//!
//! ```text
//!   ["new", "shell", "--json"]            ──► Command::New { what: Session { kind: "shell", .. }, json: true }
//!   ["wait", "shell-1", "--text", "ok"]   ──► Command::Wait { id: "shell-1", until: Text("ok"), seconds: 30.0, .. }
//!   ["key", "shell-1", "ctrl-c", "enter"] ──► Command::Key { id: "shell-1", bytes: [0x03, 0x0d], .. }
//!   ["wait", "shell-1"]                   ──► Wrong: "say what to wait for: …"
//!   ["frobnicate"]                        ──► Wrong: "frobnicate: not a command. …"
//! ```
//!
//! How the words of every command are read:
//!
//! - a word that starts with `--` is a flag, wherever it stands; some take
//!   the next word as their value (`--lines 5`);
//! - every other word is taken in order: an id, a text, a key's name;
//! - after a lone `--` every word is taken as it is, so a text may start
//!   with dashes (`dry send shell-1 -- --version`);
//! - `--help` (or `-h`) anywhere asks for the command's own help;
//! - a flag the command does not have, one given twice, or one whose value
//!   is missing is wrong, and so is a word too many.
//!
//! An id is checked here (1 to 40 of `a-z`, `0-9` and `-`): it becomes part
//! of a route's path, and nothing else may. A key's name becomes its bytes
//! here too, from the one table of keys (`dry_core::terminal::keys`).

use std::time::Duration;

use dry_core::remote::{Grant, Until, session_id};
use dry_core::terminal::keys;
use dry_core::terminal::Modes;
use serde_json::{Value, json};

use super::help;

/// How long `dry wait` waits when `--seconds` is not given.
pub const WAITS: f64 = 30.0;

/// The longest quiet `dry wait --quiet` can see, in seconds: the host is
/// asked 30 seconds at a time (`dry_client::MOST_WAIT_SECONDS`), and a
/// quiet is counted within one asking.
pub const MOST_QUIET: f64 = 25.0;

/// One command, as it was asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// `dry help`, or `--help` on the command named.
    Help(Option<&'static str>),
    Serve(Serve),
    Quit,
    New { what: What, json: bool },
    Ls { json: bool },
    Send { id: String, text: String, no_return: bool, json: bool },
    /// `bytes`: what the named keys send, in the order given.
    Key { id: String, bytes: Vec<u8>, json: bool },
    Read { id: String, lines: Option<usize>, json: bool },
    Wait { id: String, until: Until, seconds: f64, json: bool },
    Stop { id: String, json: bool },
    Rm { id: String, json: bool },
    Events,
    Follow { id: String, json: bool },
    Pair { close: bool, json: bool },
    /// `dry pair` with `--qr`, `--watch`, `--control` or `--address`: a
    /// code shown as a QR picture too (`qr`), for a remote control with
    /// this grant (`grant`; none: an ordinary pairing), its link naming
    /// the machine by its address (`by_address`) and not by its name.
    PairAs { qr: bool, grant: Option<Grant>, by_address: bool, json: bool },
    Devices { json: bool },
    /// `dry devices rm <id>`: remove a paired device.
    ForgetDevice { id: String, json: bool },
    Call { tool: String, arguments: Value, json: bool },
    /// `dry web status` or `dry web fetch`: the page this machine's server
    /// answers a phone's browser with.
    Web { asked: super::web::Asked, json: bool },
    /// `dry mcp`: be an MCP server on stdin and stdout. `from`: the folder
    /// whose state it is for, when not the one it is started in. `config`:
    /// print what to add to an agent's settings instead.
    Mcp { from: Option<String>, config: bool },
}

/// How `dry serve` runs its host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Serve {
    /// In this terminal, until Ctrl-C or `dry quit`.
    Here,
    /// Left running in the background; this program comes back.
    Detached,
    /// What `--detached` starts this program again as. Not for a person to type.
    Background,
}

/// What `dry new` makes.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// A session: a program of this kind in a terminal.
    Session { kind: String, folder: Option<String> },
    /// An instance of this engine, the first words said to it, and how a
    /// program with its own tools asks.
    Instance { engine: String, say: Option<String>, folder: Option<String>, mode: Option<String> },
}

/// Words that are no command, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    /// The command they were meant as, when its name was read.
    pub command: Option<&'static str>,
    pub sentence: String,
}

impl Wrong {
    /// What is printed: the sentence, and how the command is called.
    pub fn said(&self) -> String {
        match self.command {
            Some(command) => format!("dry {command}: {}\nusage: {}", self.sentence, help::usage(command)),
            None => format!("dry: {}", self.sentence),
        }
    }
}

/// The words of one command, sorted into those taken in order and the flags.
struct Given<'a> {
    command: &'static str,
    taken: Vec<&'a str>,
    flags: Vec<(&'a str, Option<&'a str>)>,
    help: bool,
}

impl<'a> Given<'a> {
    /// Sort `words`. `valued`: the flags that take the next word; `bare`:
    /// those that stand alone.
    fn read(command: &'static str, words: &[&'a str], valued: &[&str], bare: &[&str]) -> Result<Given<'a>, Wrong> {
        let mut given = Given { command, taken: Vec::new(), flags: Vec::new(), help: false };
        let mut words = words.iter().copied();
        while let Some(word) = words.next() {
            if word == "--" {
                given.taken.extend(words);
                break;
            }
            if word == "--help" || word == "-h" {
                given.help = true;
            } else if !word.starts_with("--") {
                given.taken.push(word);
            } else if given.flags.iter().any(|(flag, _)| *flag == word) {
                return Err(given.wrong(format!("{word} is given twice.")));
            } else if bare.contains(&word) {
                given.flags.push((word, None));
            } else if valued.contains(&word) {
                let Some(value) = words.next() else {
                    return Err(given.wrong(format!("{word} needs a value after it.")));
                };
                given.flags.push((word, Some(value)));
            } else {
                return Err(given.wrong(format!("{word} is not a flag of it.")));
            }
        }
        Ok(given)
    }

    fn wrong(&self, sentence: String) -> Wrong {
        Wrong { command: Some(self.command), sentence }
    }

    /// Whether a flag that stands alone was given.
    fn has(&self, flag: &str) -> bool {
        self.flags.iter().any(|(given, _)| *given == flag)
    }

    /// The value of a flag that takes one, when it was given.
    fn value(&self, flag: &str) -> Option<&'a str> {
        self.flags.iter().find(|(given, _)| *given == flag).and_then(|(_, value)| *value)
    }

    /// The word taken at `place`, which is an id: checked as one.
    fn id(&self, place: usize) -> Result<String, Wrong> {
        let Some(id) = self.taken.get(place) else {
            return Err(self.wrong("which session or instance? Give its id, as `dry ls` lists them (shell-1, helper-1).".to_string()));
        };
        match session_id(id) {
            Ok(id) => Ok(id.to_string()),
            Err(_) => Err(self.wrong(format!("`{id}` is not an id: an id is 1 to 40 of a-z, 0-9 and -, as shell-1."))),
        }
    }

    /// Refuse a word after the `most` that the command takes.
    fn at_most(&self, most: usize) -> Result<(), Wrong> {
        match self.taken.get(most) {
            Some(more) => Err(self.wrong(format!("`{more}` is a word too many."))),
            None => Ok(()),
        }
    }

    /// A flag's value as a number of seconds: zero or more.
    fn seconds(&self, flag: &str) -> Result<Option<f64>, Wrong> {
        let Some(given) = self.value(flag) else { return Ok(None) };
        match given.parse::<f64>() {
            Ok(seconds) if seconds.is_finite() && seconds >= 0.0 => Ok(Some(seconds)),
            _ => Err(self.wrong(format!("{flag} takes a number of seconds, as 5 or 0.5: `{given}` is none."))),
        }
    }
}

/// Read the words after `dry` as one command. The first word names it.
pub fn parse(words: &[&str]) -> Result<Command, Wrong> {
    let Some((&name, rest)) = words.split_first() else {
        return Ok(Command::Help(None));
    };
    if matches!(name, "help" | "--help" | "-h") {
        return help_for(rest);
    }
    let Some(command) = help::name(name) else {
        return Err(Wrong { command: None, sentence: format!("{name}: not a command. `dry help` lists the commands.") });
    };
    let read = |valued: &[&str], bare: &[&str]| Given::read(command, rest, valued, bare);
    let given = match command {
        "serve" => read(&[], &["--detached", "--background"])?,
        "quit" | "events" => read(&[], &[])?,
        "new" => read(&["--engine", "--say", "--folder", "--mode"], &["--json"])?,
        "send" => read(&[], &["--no-return", "--json"])?,
        "read" => read(&["--lines"], &["--json"])?,
        "wait" => read(&["--text", "--quiet", "--seconds"], &["--ended", "--reply", "--json"])?,
        "pair" => read(&[], &["--close", "--json", "--qr", "--watch", "--control", "--address"])?,
        "mcp" => read(&["--in"], &["--config"])?,
        "mission" => read(&["--folder", "--to"], &["--ask", "--fetch", "--beyond", "--json"])?,
        // ls, key, stop, rm, follow, devices, web, call.
        _ => read(&[], &["--json"])?,
    };
    if given.help {
        return Ok(Command::Help(Some(command)));
    }
    let json = given.has("--json");
    match command {
        "serve" => serve(&given),
        "quit" => given.at_most(0).map(|()| Command::Quit),
        "events" => given.at_most(0).map(|()| Command::Events),
        "new" => new(&given, json),
        "ls" => given.at_most(0).map(|()| Command::Ls { json }),
        "send" => send(&given, json),
        "key" => key(&given, json),
        "read" => read_screen(&given, json),
        "wait" => wait(&given, json),
        "stop" => Ok(Command::Stop { id: one_id(&given)?, json }),
        "rm" => Ok(Command::Rm { id: one_id(&given)?, json }),
        "follow" => Ok(Command::Follow { id: one_id(&given)?, json }),
        "pair" => pair(&given, json),
        "devices" => devices(&given, json),
        "web" => web(&given, json),
        "mission" => mission(&given, json),
        "mcp" => given.at_most(0).map(|()| Command::Mcp { from: given.value("--in").map(str::to_string), config: given.has("--config") }),
        _ => call(&given, json),
    }
}

/// `dry help`, or `dry help <command>`.
fn help_for(rest: &[&str]) -> Result<Command, Wrong> {
    match rest {
        [] => Ok(Command::Help(None)),
        ["--help" | "-h"] => Ok(Command::Help(Some("help"))),
        [topic] => match help::name(topic) {
            Some(command) => Ok(Command::Help(Some(command))),
            None => Err(Wrong { command: None, sentence: format!("{topic}: not a command. `dry help` lists the commands.") }),
        },
        [_, more, ..] => Err(Wrong { command: Some("help"), sentence: format!("`{more}` is a word too many.") }),
    }
}

/// `dry mission …`: each is one of the app's own tools, called as `dry call` calls it.
fn mission(given: &Given, json: bool) -> Result<Command, Wrong> {
    let on = |flag: &str| if given.has(flag) { Value::from("on") } else { Value::Null };
    let Some((&what, rest)) = given.taken.split_first() else {
        return Err(given.wrong("new, ls, show, say, answer, stop, go-on, open or close?".to_string()));
    };
    let name = || rest.first().map(|name| name.to_string()).ok_or_else(|| given.wrong("which mission? Give its name, as `dry mission ls` lists them.".to_string()));
    let words = |from: usize, which: &str| match rest.get(from..).map(|words| words.join(" ")).filter(|words| !words.trim().is_empty()) {
        Some(words) => Ok(words),
        None => Err(given.wrong(format!("{which}?"))),
    };
    // How many words each takes; one that takes any number ends in the person's own.
    let most = match what {
        "ls" => 1,
        "show" => 3,
        "stop" | "go-on" | "open" | "close" => 2,
        _ => usize::MAX,
    };
    given.at_most(most)?;
    let (tool, mut arguments) = match what {
        "new" => {
            let asks = if given.has("--ask") { "no" } else { "yes" };
            ("begin_mission", json!({ "wants": words(0, "what is wanted")?, "folder": given.value("--folder"), "folder_yes": asks, "fetch": on("--fetch"), "beyond": on("--beyond") }))
        }
        "ls" => ("missions", json!({})),
        "show" => ("missions", json!({ "mission": name()?, "agent": rest.get(1) })),
        "say" => ("say_to_mission", json!({ "mission": name()?, "words": words(1, "what is to be said")?, "agent": given.value("--to") })),
        "answer" => ("answer_mission", json!({ "mission": name()?, "question": rest.get(1).ok_or_else(|| given.wrong("which question? Give its number.".to_string()))?, "answer": words(2, "what is the answer")? })),
        "stop" => ("stop_mission", json!({ "mission": name()? })),
        "go-on" => ("go_on_with_mission", json!({ "mission": name()?, "fetch": on("--fetch"), "beyond": on("--beyond") })),
        "open" => ("run_made", json!({ "mission": name()? })),
        "close" => ("run_made", json!({ "mission": name()?, "open": "off" })),
        other => return Err(given.wrong(format!("`{other}` is not what it does: new, ls, show, say, answer, stop, go-on, open or close."))),
    };
    if let Some(all) = arguments.as_object_mut() {
        all.retain(|_, value| !value.is_null());
    }
    Ok(Command::Call { tool: tool.to_string(), arguments, json })
}

/// The id a command takes, when it takes nothing else.
fn one_id(given: &Given) -> Result<String, Wrong> {
    let id = given.id(0)?;
    given.at_most(1)?;
    Ok(id)
}

fn serve(given: &Given) -> Result<Command, Wrong> {
    given.at_most(0)?;
    match (given.has("--detached"), given.has("--background")) {
        (false, false) => Ok(Command::Serve(Serve::Here)),
        (true, false) => Ok(Command::Serve(Serve::Detached)),
        (false, true) => Ok(Command::Serve(Serve::Background)),
        (true, true) => Err(given.wrong("--detached is all a person gives it.".to_string())),
    }
}

/// `dry pair`: as it always was while none of the flags of a remote
/// control is given; with any of them, a `PairAs`.
fn pair(given: &Given, json: bool) -> Result<Command, Wrong> {
    given.at_most(0)?;
    let (close, qr, by_address) = (given.has("--close"), given.has("--qr"), given.has("--address"));
    let grant = match (given.has("--watch"), given.has("--control")) {
        (true, true) => return Err(given.wrong("--watch or --control, not both: a remote control is one or the other.".to_string())),
        (true, false) => Some(Grant::Watch),
        (false, true) => Some(Grant::Control),
        (false, false) => None,
    };
    if !qr && grant.is_none() && !by_address {
        return Ok(Command::Pair { close, json });
    }
    if close {
        return Err(given.wrong("--close takes the open code away, and nothing else: give it alone.".to_string()));
    }
    if by_address && grant.is_none() {
        return Err(given.wrong("--address is for a remote control's code (--watch or --control): an ordinary code always names the address.".to_string()));
    }
    Ok(Command::PairAs { qr, grant, by_address, json })
}

/// `dry devices`, or `dry devices rm <id>`.
fn devices(given: &Given, json: bool) -> Result<Command, Wrong> {
    if given.taken.first() != Some(&"rm") {
        return given.at_most(0).map(|()| Command::Devices { json });
    }
    let Some(id) = given.taken.get(1) else {
        return Err(given.wrong("which device? Give its id, as `dry devices` lists them (d1).".to_string()));
    };
    given.at_most(2)?;
    // A device's id is `d` and a number: checked here, as every id is.
    let number = id.strip_prefix('d').filter(|digits| !digits.is_empty() && digits.len() <= 18 && digits.bytes().all(|digit| digit.is_ascii_digit()));
    match number {
        Some(_) => Ok(Command::ForgetDevice { id: id.to_string(), json }),
        None => Err(given.wrong(format!("`{id}` is not a device's id: one is d and a number, as d1."))),
    }
}

/// `dry web status`, or `dry web fetch`.
fn web(given: &Given, json: bool) -> Result<Command, Wrong> {
    let asked = match given.taken.first() {
        Some(&"status") => super::web::Asked::Status,
        Some(&"fetch") => super::web::Asked::Fetch,
        Some(other) => return Err(given.wrong(format!("`{other}` is not what it does: status, or fetch."))),
        None => return Err(given.wrong("status, or fetch? `dry web status` says which page is kept; `dry web fetch` fetches it.".to_string())),
    };
    given.at_most(1)?;
    Ok(Command::Web { asked, json })
}

fn new(given: &Given, json: bool) -> Result<Command, Wrong> {
    let folder = given.value("--folder").map(str::to_string);
    let what = match (given.taken.first(), given.value("--engine")) {
        (Some(_), Some(_)) => return Err(given.wrong("a session's kind or --engine, not both: one thing is made at a time.".to_string())),
        (None, None) => return Err(given.wrong("what should be made? A session's kind (shell, claude, codex), or --engine <name> for an instance (helper, builder, coder).".to_string())),
        (Some(kind), None) => {
            if given.value("--say").is_some() {
                return Err(given.wrong("--say is for an instance (--engine <name>). Into a session, type with `dry send`.".to_string()));
            }
            if given.value("--mode").is_some() {
                return Err(given.wrong("--mode is for an instance (--engine <name>): in its terminal, a program is told so by you.".to_string()));
            }
            given.at_most(1)?;
            What::Session { kind: kind.to_string(), folder }
        }
        (None, Some(engine)) => What::Instance { engine: engine.to_string(), say: given.value("--say").map(str::to_string), folder, mode: given.value("--mode").map(str::to_string) },
    };
    Ok(Command::New { what, json })
}

fn send(given: &Given, json: bool) -> Result<Command, Wrong> {
    let id = given.id(0)?;
    // Several words are one text, with a space between: what a shell
    // makes of `dry send shell-1 echo hi`.
    let text = given.taken[1..].join(" ");
    let no_return = given.has("--no-return");
    if text.is_empty() && (given.taken.len() < 2 || no_return) {
        return Err(given.wrong(format!("what should be sent to {id}? Give the text after the id.")));
    }
    Ok(Command::Send { id, text, no_return, json })
}

fn key(given: &Given, json: bool) -> Result<Command, Wrong> {
    let id = given.id(0)?;
    let names = &given.taken[1..];
    if names.is_empty() {
        return Err(given.wrong(format!("which key should be pressed in {id}? A key is one of: {}.", keys::NAMES)));
    }
    let mut bytes = Vec::new();
    for name in names {
        let Some((key, held)) = keys::named(name) else {
            return Err(given.wrong(format!("`{name}` is no key. A key is one of: {}.", keys::NAMES)));
        };
        // As a terminal that was asked for nothing sends them: this
        // program cannot see what the session's program asked for.
        bytes.extend(keys::bytes(key, held, &Modes::default()));
    }
    Ok(Command::Key { id, bytes, json })
}

fn read_screen(given: &Given, json: bool) -> Result<Command, Wrong> {
    let id = one_id(given)?;
    let lines = match given.value("--lines") {
        None => None,
        Some(count) => match count.parse::<usize>() {
            Ok(count) if count > 0 => Some(count),
            _ => return Err(given.wrong(format!("--lines takes a number of lines, 1 or more: `{count}` is none."))),
        },
    };
    Ok(Command::Read { id, lines, json })
}

fn wait(given: &Given, json: bool) -> Result<Command, Wrong> {
    let id = one_id(given)?;
    let mut waited_for = Vec::new();
    if let Some(text) = given.value("--text") {
        if text.is_empty() {
            return Err(given.wrong("--text takes the text to wait for: an empty one is always shown.".to_string()));
        }
        waited_for.push(Until::Text(text.to_string()));
    }
    if given.has("--ended") {
        waited_for.push(Until::Ended);
    }
    if given.has("--reply") {
        waited_for.push(Until::Reply);
    }
    if let Some(quiet) = given.seconds("--quiet")? {
        if quiet > MOST_QUIET {
            return Err(given.wrong(format!("--quiet takes {MOST_QUIET} seconds at most: the host is asked 30 seconds at a time, and a quiet is counted within one asking.")));
        }
        waited_for.push(Until::Quiet(Duration::from_secs_f64(quiet)));
    }
    let until = match waited_for.len() {
        0 => return Err(given.wrong("say what to wait for: --text <text>, --ended, --reply or --quiet <seconds>.".to_string())),
        1 => waited_for.remove(0),
        _ => return Err(given.wrong("one thing is waited for at a time: --text, --ended, --reply or --quiet, not two.".to_string())),
    };
    let seconds = given.seconds("--seconds")?.unwrap_or(WAITS);
    Ok(Command::Wait { id, until, seconds, json })
}

fn call(given: &Given, json: bool) -> Result<Command, Wrong> {
    let Some(tool) = given.taken.first() else {
        return Err(given.wrong("which tool? `dry --tools` lists them, each with what it takes.".to_string()));
    };
    given.at_most(2)?;
    let arguments = match given.taken.get(1) {
        None => Value::Object(serde_json::Map::new()),
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(arguments) => arguments,
            Err(problem) => return Err(given.wrong(format!("the arguments of {tool} are not JSON: {problem}"))),
        },
    };
    Ok(Command::Call { tool: tool.to_string(), arguments, json })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The sentence a wrong call is refused with.
    fn refused(words: &[&str]) -> String {
        match parse(words) {
            Err(wrong) => wrong.sentence,
            Ok(command) => panic!("{words:?} read as {command:?}"),
        }
    }

    #[test]
    fn new_makes_a_session_of_a_kind_or_an_instance_of_an_engine() {
        let session = |kind: &str, folder: Option<&str>| What::Session { kind: kind.into(), folder: folder.map(str::to_string) };
        assert_eq!(parse(&["new", "shell", "--json"]), Ok(Command::New { what: session("shell", None), json: true }));
        assert_eq!(parse(&["new", "--json", "claude"]), Ok(Command::New { what: session("claude", None), json: true }), "a flag stands anywhere");
        assert_eq!(parse(&["new", "shell", "--folder", "~/notes"]), Ok(Command::New { what: session("shell", Some("~/notes")), json: false }));
        // What is a kind is the host's to say: any word is passed on.
        assert_eq!(parse(&["new", "fish"]), Ok(Command::New { what: session("fish", None), json: false }));
        let helper = What::Instance { engine: "helper".into(), say: None, folder: None, mode: None };
        assert_eq!(parse(&["new", "--engine", "helper"]), Ok(Command::New { what: helper, json: false }));
        let builder = What::Instance { engine: "builder".into(), say: Some("say hi".into()), folder: Some("/tmp/work".into()), mode: None };
        assert_eq!(parse(&["new", "--engine", "builder", "--say", "say hi", "--folder", "/tmp/work", "--json"]), Ok(Command::New { what: builder, json: true }));

        assert!(refused(&["new"]).starts_with("what should be made?"));
        let coder = What::Instance { engine: "coder".into(), say: None, folder: None, mode: Some("plan".into()) };
        assert_eq!(parse(&["new", "--engine", "coder", "--mode", "plan"]), Ok(Command::New { what: coder, json: false }));
        assert!(refused(&["new", "claude", "--mode", "plan"]).starts_with("--mode is for an instance"));
        assert!(refused(&["new", "shell", "--engine", "helper"]).starts_with("a session's kind or --engine, not both"));
        assert!(refused(&["new", "shell", "--say", "hi"]).starts_with("--say is for an instance"));
        assert_eq!(refused(&["new", "shell", "claude"]), "`claude` is a word too many.");
        assert_eq!(refused(&["new", "--engine"]), "--engine needs a value after it.");
        assert_eq!(refused(&["new", "shell", "--json", "--json"]), "--json is given twice.");
    }

    #[test]
    fn ls_events_quit_pair_and_devices_take_no_word_of_their_own() {
        assert_eq!(parse(&["ls"]), Ok(Command::Ls { json: false }));
        assert_eq!(parse(&["ls", "--json"]), Ok(Command::Ls { json: true }));
        assert_eq!(parse(&["events"]), Ok(Command::Events));
        assert_eq!(parse(&["quit"]), Ok(Command::Quit));
        assert_eq!(parse(&["pair"]), Ok(Command::Pair { close: false, json: false }));
        assert_eq!(parse(&["pair", "--close", "--json"]), Ok(Command::Pair { close: true, json: true }));
        assert_eq!(parse(&["devices", "--json"]), Ok(Command::Devices { json: true }));
        assert_eq!(refused(&["ls", "shell-1"]), "`shell-1` is a word too many.");
        assert_eq!(refused(&["ls", "--wide"]), "--wide is not a flag of it.");
        assert_eq!(refused(&["quit", "now"]), "`now` is a word too many.");
        assert_eq!(refused(&["events", "--json"]), "--json is not a flag of it.");
        assert_eq!(refused(&["devices", "d1"]), "`d1` is a word too many.");
    }

    #[test]
    fn pair_with_a_flag_of_the_remote_control_asks_for_a_qr_picture_a_grant_or_the_address() {
        let pair_as = |qr: bool, grant: Option<Grant>, by_address: bool, json: bool| Ok(Command::PairAs { qr, grant, by_address, json });
        assert_eq!(parse(&["pair", "--qr"]), pair_as(true, None, false, false), "an ordinary code, with its picture");
        assert_eq!(parse(&["pair", "--qr", "--watch"]), pair_as(true, Some(Grant::Watch), false, false));
        assert_eq!(parse(&["pair", "--control", "--qr", "--json"]), pair_as(true, Some(Grant::Control), false, true));
        assert_eq!(parse(&["pair", "--watch"]), pair_as(false, Some(Grant::Watch), false, false), "a remote control's code without its picture");
        assert_eq!(parse(&["pair", "--qr", "--control", "--address"]), pair_as(true, Some(Grant::Control), true, false));
        // With none of them it is the command it always was.
        assert_eq!(parse(&["pair", "--json"]), Ok(Command::Pair { close: false, json: true }));
        assert_eq!(refused(&["pair", "--watch", "--control"]), "--watch or --control, not both: a remote control is one or the other.");
        assert_eq!(refused(&["pair", "--qr", "--close"]), "--close takes the open code away, and nothing else: give it alone.");
        assert_eq!(refused(&["pair", "--qr", "--address"]), "--address is for a remote control's code (--watch or --control): an ordinary code always names the address.");
        assert_eq!(refused(&["pair", "--admin"]), "--admin is not a flag of it.");
        assert_eq!(refused(&["pair", "--qr", "control"]), "`control` is a word too many.");
    }

    #[test]
    fn devices_rm_takes_the_id_of_one_device() {
        assert_eq!(parse(&["devices", "rm", "d2"]), Ok(Command::ForgetDevice { id: "d2".into(), json: false }));
        assert_eq!(parse(&["devices", "rm", "d12", "--json"]), Ok(Command::ForgetDevice { id: "d12".into(), json: true }));
        assert_eq!(refused(&["devices", "rm"]), "which device? Give its id, as `dry devices` lists them (d1).");
        assert_eq!(refused(&["devices", "rm", "d1", "d2"]), "`d2` is a word too many.");
        for no_id in ["phone", "d", "D1", "d1x", "../d1", "shell-1"] {
            assert_eq!(refused(&["devices", "rm", no_id]), format!("`{no_id}` is not a device's id: one is d and a number, as d1."));
        }
        // Any other word after `devices` is one too many, as before.
        assert_eq!(refused(&["devices", "forget", "d1"]), "`forget` is a word too many.");
    }

    #[test]
    fn serve_runs_here_or_detached_and_nothing_else() {
        assert_eq!(parse(&["serve"]), Ok(Command::Serve(Serve::Here)));
        assert_eq!(parse(&["serve", "--detached"]), Ok(Command::Serve(Serve::Detached)));
        assert_eq!(parse(&["serve", "--background"]), Ok(Command::Serve(Serve::Background)));
        assert_eq!(refused(&["serve", "--window"]), "--window is not a flag of it.");
        assert_eq!(refused(&["serve", "--detached", "more"]), "`more` is a word too many.");
        assert_eq!(refused(&["serve", "--detached", "--background"]), "--detached is all a person gives it.");
    }

    #[test]
    fn send_takes_an_id_and_a_text_and_several_words_are_one_text() {
        let send = |text: &str, no_return: bool, json: bool| Ok(Command::Send { id: "shell-1".into(), text: text.into(), no_return, json });
        assert_eq!(parse(&["send", "shell-1", "echo hi"]), send("echo hi", false, false));
        assert_eq!(parse(&["send", "shell-1", "echo", "hi"]), send("echo hi", false, false));
        assert_eq!(parse(&["send", "shell-1", "ls", "--no-return", "--json"]), send("ls", true, true));
        // After a lone `--` a word is taken as it is, dashes and all.
        assert_eq!(parse(&["send", "shell-1", "--", "--version", "--json"]), send("--version --json", false, false));
        // An empty text with its Return is a Return alone.
        assert_eq!(parse(&["send", "shell-1", ""]), send("", false, false));

        assert!(refused(&["send"]).starts_with("which session or instance?"));
        assert_eq!(refused(&["send", "shell-1"]), "what should be sent to shell-1? Give the text after the id.");
        assert_eq!(refused(&["send", "shell-1", "", "--no-return"]), "what should be sent to shell-1? Give the text after the id.");
        assert_eq!(refused(&["send", "shell-1", "--version"]), "--version is not a flag of it.");
        assert_eq!(refused(&["send", "Shell 1", "ls"]), "`Shell 1` is not an id: an id is 1 to 40 of a-z, 0-9 and -, as shell-1.");
        assert!(refused(&["send", "../quit", "ls"]).contains("is not an id"), "an id never changes a route's path");
    }

    #[test]
    fn key_turns_names_into_the_bytes_of_the_one_table_and_an_unknown_name_is_said() {
        let key = |bytes: &[u8]| Ok(Command::Key { id: "shell-1".into(), bytes: bytes.to_vec(), json: false });
        assert_eq!(parse(&["key", "shell-1", "ctrl-c"]), key(&[0x03]));
        assert_eq!(parse(&["key", "shell-1", "ctrl-d"]), key(&[0x04]));
        assert_eq!(parse(&["key", "shell-1", "enter"]), key(b"\r"));
        assert_eq!(parse(&["key", "shell-1", "esc", ":", "q", "enter"]), key(b"\x1b:q\r"));
        assert_eq!(parse(&["key", "shell-1", "up", "down", "left", "right", "tab"]), key(b"\x1b[A\x1b[B\x1b[D\x1b[C\t"));
        // A key named `-` is a word, not a flag.
        assert_eq!(parse(&["key", "shell-1", "-"]), key(b"-"));
        assert_eq!(parse(&["key", "shell-1", "f5", "--json"]), Ok(Command::Key { id: "shell-1".into(), bytes: b"\x1b[15~".to_vec(), json: true }));

        let unknown = refused(&["key", "shell-1", "entr"]);
        assert!(unknown.starts_with("`entr` is no key. A key is one of: enter, tab, esc,"), "{unknown}");
        assert!(refused(&["key", "shell-1"]).starts_with("which key should be pressed in shell-1?"));
        assert!(refused(&["key"]).starts_with("which session or instance?"));
    }

    #[test]
    fn read_takes_an_id_and_how_many_lines() {
        assert_eq!(parse(&["read", "shell-1"]), Ok(Command::Read { id: "shell-1".into(), lines: None, json: false }));
        assert_eq!(parse(&["read", "shell-1", "--lines", "5", "--json"]), Ok(Command::Read { id: "shell-1".into(), lines: Some(5), json: true }));
        assert_eq!(parse(&["read", "--lines", "5", "helper-1"]), Ok(Command::Read { id: "helper-1".into(), lines: Some(5), json: false }));
        assert_eq!(refused(&["read", "shell-1", "--lines", "many"]), "--lines takes a number of lines, 1 or more: `many` is none.");
        assert_eq!(refused(&["read", "shell-1", "--lines", "0"]), "--lines takes a number of lines, 1 or more: `0` is none.");
        assert_eq!(refused(&["read", "shell-1", "--lines"]), "--lines needs a value after it.");
        assert!(refused(&["read"]).starts_with("which session or instance?"));
        assert_eq!(refused(&["read", "shell-1", "shell-2"]), "`shell-2` is a word too many.");
    }

    #[test]
    fn wait_takes_one_thing_to_wait_for_and_two_at_once_are_refused() {
        let wait = |until: Until, seconds: f64| Ok(Command::Wait { id: "shell-1".into(), until, seconds, json: false });
        assert_eq!(parse(&["wait", "shell-1", "--text", "it-is-42"]), wait(Until::Text("it-is-42".into()), WAITS));
        assert_eq!(parse(&["wait", "shell-1", "--ended", "--seconds", "5"]), wait(Until::Ended, 5.0));
        assert_eq!(parse(&["wait", "shell-1", "--reply", "--seconds", "0.5"]), wait(Until::Reply, 0.5));
        assert_eq!(parse(&["wait", "shell-1", "--quiet", "1.5"]), wait(Until::Quiet(Duration::from_millis(1500)), WAITS));
        assert_eq!(parse(&["wait", "--seconds", "0", "--ended", "shell-1", "--json"]), Ok(Command::Wait { id: "shell-1".into(), until: Until::Ended, seconds: 0.0, json: true }));

        assert_eq!(refused(&["wait", "shell-1"]), "say what to wait for: --text <text>, --ended, --reply or --quiet <seconds>.");
        let two = "one thing is waited for at a time: --text, --ended, --reply or --quiet, not two.";
        assert_eq!(refused(&["wait", "shell-1", "--text", "ok", "--ended"]), two);
        assert_eq!(refused(&["wait", "shell-1", "--ended", "--reply"]), two);
        assert_eq!(refused(&["wait", "shell-1", "--quiet", "1", "--text", "ok"]), two);
        assert_eq!(refused(&["wait", "shell-1", "--ended", "--seconds", "soon"]), "--seconds takes a number of seconds, as 5 or 0.5: `soon` is none.");
        assert_eq!(refused(&["wait", "shell-1", "--ended", "--seconds", "-1"]), "--seconds takes a number of seconds, as 5 or 0.5: `-1` is none.");
        assert!(refused(&["wait", "shell-1", "--quiet", "60"]).starts_with("--quiet takes 25 seconds at most"));
        assert!(refused(&["wait", "shell-1", "--text", ""]).starts_with("--text takes the text to wait for"));
        assert_eq!(refused(&["wait", "shell-1", "--text"]), "--text needs a value after it.");
        assert!(refused(&["wait", "--ended"]).starts_with("which session or instance?"));
    }

    #[test]
    fn stop_rm_and_follow_take_an_id() {
        assert_eq!(parse(&["stop", "shell-1"]), Ok(Command::Stop { id: "shell-1".into(), json: false }));
        assert_eq!(parse(&["rm", "shell-1", "--json"]), Ok(Command::Rm { id: "shell-1".into(), json: true }));
        assert_eq!(parse(&["follow", "shell-1"]), Ok(Command::Follow { id: "shell-1".into(), json: false }));
        for command in ["stop", "rm", "follow"] {
            assert!(refused(&[command]).starts_with("which session or instance?"), "{command}");
            assert_eq!(refused(&[command, "shell-1", "shell-2"]), "`shell-2` is a word too many.", "{command}");
        }
    }

    #[test]
    fn call_takes_a_tool_and_its_json_arguments() {
        assert_eq!(parse(&["call", "list_components"]), Ok(Command::Call { tool: "list_components".into(), arguments: json!({}), json: false }));
        let asked = parse(&["call", "start_session", r#"{"kind":"shell"}"#, "--json"]);
        assert_eq!(asked, Ok(Command::Call { tool: "start_session".into(), arguments: json!({ "kind": "shell" }), json: true }));
        assert!(refused(&["call"]).starts_with("which tool?"));
        assert!(refused(&["call", "start_session", "kind=shell"]).starts_with("the arguments of start_session are not JSON: "));
        assert_eq!(refused(&["call", "serve", "{}", "{}"]), "`{}` is a word too many.");
    }

    #[test]
    fn a_mission_is_begun_steered_and_stopped_by_the_tools_of_the_app() {
        let called = |words: &[&str]| match parse(words) {
            Ok(Command::Call { tool, arguments, .. }) => (tool, arguments),
            other => panic!("{words:?}: {other:?}"),
        };
        assert_eq!(called(&["mission", "new", "a", "shop", "--folder", "shop", "--fetch"]), ("begin_mission".into(), json!({ "wants": "a shop", "folder": "shop", "folder_yes": "yes", "fetch": "on" })));
        assert_eq!(called(&["mission", "new", "a shop", "--ask"]).1["folder_yes"], "no");
        assert_eq!(called(&["mission", "say", "shop", "make", "it", "blue", "--to", "cart"]), ("say_to_mission".into(), json!({ "mission": "shop", "words": "make it blue", "agent": "cart" })));
        assert_eq!(called(&["mission", "answer", "shop", "2", "yes"]), ("answer_mission".into(), json!({ "mission": "shop", "question": "2", "answer": "yes" })));
        assert_eq!(called(&["mission", "stop", "every"]), ("stop_mission".into(), json!({ "mission": "every" })));
        assert_eq!(called(&["mission", "show", "shop", "cart"]), ("missions".into(), json!({ "mission": "shop", "agent": "cart" })));
        assert_eq!(refused(&["mission", "new"]), "what is wanted?");
        assert!(refused(&["mission", "stop"]).starts_with("which mission?"));
        assert_eq!(refused(&["mission", "stop", "shop", "now"]), "`now` is a word too many.");
    }

    #[test]
    fn web_takes_one_word_status_or_fetch() {
        use crate::cli::web::Asked;
        assert_eq!(parse(&["web", "status"]), Ok(Command::Web { asked: Asked::Status, json: false }));
        assert_eq!(parse(&["web", "fetch", "--json"]), Ok(Command::Web { asked: Asked::Fetch, json: true }));
        assert_eq!(refused(&["web"]), "status, or fetch? `dry web status` says which page is kept; `dry web fetch` fetches it.");
        assert_eq!(refused(&["web", "serve"]), "`serve` is not what it does: status, or fetch.");
        assert_eq!(refused(&["web", "fetch", "https://example.org/"]), "`https://example.org/` is a word too many.");
        assert_eq!(refused(&["web", "fetch", "--from", "x"]), "--from is not a flag of it.");
    }

    #[test]
    fn help_is_asked_for_by_its_word_or_by_a_flag_on_any_command() {
        assert_eq!(parse(&[]), Ok(Command::Help(None)));
        assert_eq!(parse(&["help"]), Ok(Command::Help(None)));
        assert_eq!(parse(&["--help"]), Ok(Command::Help(None)));
        assert_eq!(parse(&["-h"]), Ok(Command::Help(None)));
        assert_eq!(parse(&["help", "wait"]), Ok(Command::Help(Some("wait"))));
        for command in help::names() {
            assert_eq!(parse(&[command, "--help"]), Ok(Command::Help(Some(command))), "{command}");
        }
        // Asked for among other words, it is still what is given: nothing is done.
        assert_eq!(parse(&["send", "shell-1", "ls", "--help"]), Ok(Command::Help(Some("send"))));
        assert_eq!(parse(&["wait", "-h"]), Ok(Command::Help(Some("wait"))));
        assert_eq!(refused(&["help", "frobnicate"]), "frobnicate: not a command. `dry help` lists the commands.");
    }

    #[test]
    fn a_word_that_is_no_command_is_said_with_where_the_commands_are_listed() {
        let wrong = parse(&["frobnicate", "shell-1"]).unwrap_err();
        assert_eq!(wrong, Wrong { command: None, sentence: "frobnicate: not a command. `dry help` lists the commands.".into() });
        assert_eq!(wrong.said(), "dry: frobnicate: not a command. `dry help` lists the commands.");
        // A wrong call of a command says how the command is called.
        let said = parse(&["wait", "shell-1"]).unwrap_err().said();
        assert_eq!(said, format!("dry wait: say what to wait for: --text <text>, --ended, --reply or --quiet <seconds>.\nusage: {}", help::usage("wait")));
    }
}
