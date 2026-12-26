//! `dry mcp`: dry as an MCP server, so an agent's own program (claude,
//! codex) can drive dry itself: start a session, type into it, read its
//! screen, hand a task to an instance.
//!
//! ```text
//!   claude ── {"method":"tools/call","params":{"name":"send","arguments":{"id":"shell-1","text":"ls"}}} ──► stdin
//!                                                                                                          │
//!   dry mcp:  the tool's arguments ──► the words of the command (`send -- shell-1 ls`) ──► parse.rs ──► a Command
//!             ──► the command's own file (`send.rs`), which asks the host of ./state as `dry send` does
//!             ──► what it printed is the tool's result                                                     │
//!   claude ◄── {"result":{"content":[{"type":"text","text":"Typed."}],"isError":false}} ◄──────────────── stdout
//! ```
//!
//! The protocol is the core's (`dry_core::mcp`): this file holds the table
//! of tools, and does each one. Stdout carries the protocol and nothing
//! else, a line a message; nothing is logged anywhere.
//!
//! A SMALL table, on purpose: eleven tools, each one command of the command
//! line, so what an agent can do here is what a person can type, checked
//! by the same code.
//!
//! | tool             | the command          | with no host running |
//! |------------------|----------------------|----------------------|
//! | `start_session`  | `dry new <kind>`     | starts one in the background |
//! | `start_instance` | `dry new --engine`   | starts one |
//! | `list`           | `dry ls`             | refuses, and says how to start one |
//! | `send`           | `dry send`           | starts one |
//! | `key`            | `dry key`            | starts one |
//! | `read`           | `dry read`           | refuses |
//! | `wait`           | `dry wait`           | starts one |
//! | `stop`           | `dry stop`           | refuses |
//! | `save`, `set`, `remove`, and `list` of a kind and `read` of an address | `dry call` of the same name | starts one |
//!
//! The last are of what the app keeps: its pages, themes, records and the
//! rest (`kinds.rs`). They are judged by the marks of their kind as a call
//! of the app's own models is; but nobody can be asked here, so what asks
//! is refused (`model::runs_unasked`), until the person lets it run freely.
//!
//! What the person closed to agents on the page Permissions is closed here
//! too (`closed`).
//!
//! What is left out, and why. Nothing here quits the host, switches what
//! the server lets other devices do, pairs a device, removes a session,
//! keeps a model's endpoint or its key, or calls any other tool of the app
//! (`dry call`): each of those changes what the person set up, or who may
//! reach it. And nothing here answers the question an instance asks before
//! it runs a command: that yes is the person's, and an agent that could
//! give it would take the person out of it. An instance that asks waits
//! for the person, in the app.
//!
//! What a tool's description says is what the agent's model knows of it,
//! so each says what it does, when to use it, and what comes back.
//!
//! One call is done at a time, in the order the lines came: a `wait` holds
//! the next line until it ends (300 seconds at most), and a
//! `notifications/cancelled` does not cut it short.

use std::io::{BufRead, Write};
use std::path::Path;

use dry_core::mcp::{Outcome, Server, Tool};
use serde_json::{Value, json};

use crate::{kinds, state};
use crate::tools::may::{Marks, May};
use crate::tools::model;

use super::parse::{self, Command};
use super::{DONE, REFUSED, Says, ask_the_host};

/// The most seconds one `wait` lasts here. An agent's program gives a tool
/// only so long to answer; a longer wait is asked for again.
pub const MOST_WAIT: f64 = 300.0;

/// One tool this server offers.
struct Offered {
    name: &'static str,
    /// What the agent's model reads about it.
    about: &'static str,
    /// What it takes: each value's name, its JSON type, what it is, and
    /// whether it must be given.
    takes: &'static [(&'static str, &'static str, &'static str, bool)],
    /// The words of the command it is, from its arguments.
    words: fn(&Given) -> Result<Vec<String>, String>,
}

/// What the agent's model is told about the server as a whole.
const INSTRUCTIONS: &str = "dry runs things for the person on their machine and keeps them running: sessions (a program in a real terminal: a shell, or an agent's own terminal program) and instances (an agent of dry's own that does a task by itself). Everything has an id, such as shell-1 or helper-1; list gives them. What the app itself is made of and keeps (pages, themes, records, preferences) has an address, such as page/home: list with a kind, read with an address, save, set and remove. To run a command in a terminal: start_session, then send the command, then wait until its output shows or it is quiet, then read the screen. To hand over a whole task: start_instance with the task in say, then wait until it replies. An instance that asks the person before it runs a command waits for the person; you cannot answer for them.";

/// The tools, in the order they are listed.
const TOOLS: [Offered; 11] = [
    Offered {
        name: "start_session",
        about: "Starts a terminal session: a program in a real terminal that stays open on the person's machine, with their own rights. Use it when the work needs a terminal over several steps: a long build, a program that asks questions, another agent's terminal program. Gives back the new session's id, such as shell-1, which send, key, read, wait and stop take.",
        takes: &[
            ("kind", "string", "What runs in the terminal: \"shell\" (the person's login shell), \"claude\" or \"codex\".", true),
            ("folder", "string", "The folder it starts in: a whole path, or one from the home folder such as ~/notes. Left out: the home folder.", false),
        ],
        words: |given| {
            let mut words = vec!["new".to_string()];
            words.extend(given.flag("--folder", "folder")?);
            Ok([words, vec!["--".to_string(), given.text("kind")?]].concat())
        },
    },
    Offered {
        name: "list",
        about: "Lists every session and every instance the host keeps, a line each: its id, its kind or engine, how it stands (running, ended and how, waiting, asking the person), then a session's folder or an instance's last words. Use it to find an id, or to see what still runs before you start something new. With a kind, the names of all the app keeps of it instead.",
        takes: &[("kind", "string", "A kind of what the app keeps: {kinds}; or an object's own name for its records. Left out: what runs.", false)],
        words: |given| if given.value("kind").is_some() { given.as_a_call() } else { Ok(vec!["ls".to_string()]) },
    },
    Offered {
        name: "send",
        about: "Types a text into a session's terminal and presses Return, as the keyboard would; given an instance's id, says the words to that instance as its next task. Use it to run a command in a session, or to tell an instance what to do next. It comes back at once, before the program has done anything with the text: follow it with wait, then read.",
        takes: &[
            ("id", "string", "The session's or the instance's id: shell-1, helper-1.", true),
            ("text", "string", "The text to type, or the words to say.", true),
            ("no_return", "boolean", "true: type the text without the Return after it. A session only.", false),
        ],
        words: |given| {
            let mut words = vec!["send".to_string()];
            if given.yes("no_return")? {
                words.push("--no-return".to_string());
            }
            Ok([words, vec!["--".to_string(), given.text("id")?, given.text("text")?]].concat())
        },
    },
    Offered {
        name: "key",
        about: "Presses keys in a session's terminal, in the order given: the ones a text cannot say, such as ctrl-c to interrupt what runs, esc, tab, or an arrow. Use it to stop a command, or to move in a program that draws on the whole screen. A text is typed with send, not with this.",
        takes: &[
            ("id", "string", "The session's id: shell-1.", true),
            ("keys", "array", "The keys, each by its name: enter, tab, esc, backspace, space, up, down, left, right, home, end, pageup, pagedown, insert, delete, f1 to f12, or one character; each with ctrl-, alt- or shift- before it (ctrl-c, shift-tab).", true),
        ],
        words: |given| Ok([vec!["key".to_string(), "--".to_string(), given.text("id")?], given.texts("keys")?].concat()),
    },
    Offered {
        name: "read",
        about: "Gives back what a session's terminal shows now, as plain text a line each; given an instance's id, its run turn by turn: what it was told, what its model answered, each tool it called and what came back. Use it after wait, to see what a command printed or what an instance did. Given an address instead, one thing the app keeps, as its text. It only looks: nothing is typed or changed.",
        takes: &[
            ("id", "string", "The session's or the instance's id: shell-1, helper-1.", false),
            ("address", "string", "In place of an id: what of the app, as its kind, a slash and its name, such as page/home; for one value of it, # and its key after that, such as theme/Sea#dark.color-accent.", false),
            ("lines", "integer", "Only the last this many lines of the screen, or turns of the run. Left out: all of it.", false),
        ],
        words: |given| {
            if given.value("address").is_some() {
                return given.as_a_call();
            }
            let mut words = vec!["read".to_string()];
            words.extend(given.flag("--lines", "lines")?);
            Ok([words, vec!["--".to_string(), given.text("id")?]].concat())
        },
    },
    Offered {
        name: "wait",
        about: "Waits until one thing is so of a session or an instance, and says how the wait ended: its screen shows a text, its screen did not change for a while, its program ended, or (an instance) its model replied. Use it after send, in place of reading again and again. When the time runs out, or a program ended before its text showed, the result is a failure that says so; an instance's reply is given back whole.",
        takes: &[
            ("id", "string", "The session's or the instance's id: shell-1, helper-1.", true),
            ("until", "string", "What to wait for: \"text\" (the screen shows the text given), \"quiet\" (the screen did not change for the seconds given in quiet), \"ended\" (the session's program ended), or \"reply\" (the instance answered, and waits for words again).", true),
            ("text", "string", "For until \"text\": the text to wait for, exactly as it will show.", false),
            ("quiet", "number", "For until \"quiet\": how many seconds without a change count as quiet, 25 at most. Left out: 2.", false),
            ("seconds", "number", "The most to wait, in seconds, 300 at most. Left out: 30. For longer, wait again.", false),
        ],
        words: waits,
    },
    Offered {
        name: "stop",
        about: "Stops a session's program (its terminal is closed, and it stays listed, as ended), or an instance's run (every call not yet done is closed, and it waits for words). Use it when a program hangs, or when work should not go on. Nothing is removed: a stopped instance goes on when it is told something with send.",
        takes: &[("id", "string", "The session's or the instance's id: shell-1, helper-1.", true)],
        words: |given| Ok(vec!["stop".to_string(), "--".to_string(), given.text("id")?]),
    },
    Offered {
        name: "start_instance",
        about: "Starts an instance: an agent of dry's own, with a model, a few tools and a folder to work in, that does a task by itself, step by step. Use it to hand a whole task to another agent while you go on with your own; give the task in say. Gives back its id, such as helper-1: wait with until \"reply\" for its answer, and read to see what it did. When it asks the person before it runs a command, only the person can answer, in dry: a wait then runs out, and list shows it asking.",
        takes: &[
            ("engine", "string", "The engine it runs: \"helper\" (does what it is asked in one go) or \"builder\" (plans a change, builds it, then proves it); or the name of an engine file of the person's own in the state's engines folder. Left out: helper.", false),
            ("say", "string", "Its first words: the task. Left out: it waits to be told one, with send.", false),
            ("folder", "string", "The folder of the person's it works in: a whole path, or one from the home folder such as ~/notes. Left out: a new folder of its own.", false),
        ],
        words: |given| {
            let engine = given.maybe("engine")?.unwrap_or_else(|| crate::instances::ENGINE.to_string());
            let mut words = vec!["new".to_string(), "--engine".to_string(), engine];
            words.extend(given.flag("--say", "say")?);
            words.extend(given.flag("--folder", "folder")?);
            Ok(words)
        },
    },
    Offered {
        name: "save",
        about: "Keeps a thing of the app under its name, a new one or a changed one, from its whole text; of a theme, only the lines that change. Use it to add or change a page, a component, a theme or a record, after you read one of the same kind for the form of its text. A mistake is said with its line and nothing is kept; a change to a page that is there waits until the person keeps it in the app.",
        takes: &[("kind", "string", "Its kind, as list takes it.", true), ("name", "string", "Its name. Left out for the prompt, and for all the person's keys as one file.", false), ("text", "string", "Its text, as read gives one of the same kind.", true)],
        words: |given| given.as_a_call(),
    },
    Offered {
        name: "set",
        about: "Changes one value of a thing of the app and leaves the rest as it is: of a theme, of a record, or one of the preferences. Use it for a small change, in place of save. Gives back what it is now.",
        takes: &[("address", "string", "Which value: theme/Sea#dark.color-accent, projects/dry#title, preference/font.", true), ("value", "string", "What it is from now on. Left out: its own value is taken away, and what is under it shows again.", false)],
        words: |given| given.as_a_call(),
    },
    Offered {
        name: "remove",
        about: "Takes away a thing of the person's own that the app keeps; what the app ships under that name, if anything, is there again. Use it only for what you were asked to remove. It is refused while something else uses it, and says what does.",
        takes: &[("kind", "string", "Its kind, as list takes it.", true), ("name", "string", "Its name; left out for the prompt, and for all the person's keys.", false)],
        words: |given| given.as_a_call(),
    },
];

/// The words of `dry wait` for the tool's arguments.
fn waits(given: &Given) -> Result<Vec<String>, String> {
    let mut words = vec!["wait".to_string()];
    match given.text("until")?.as_str() {
        "text" => match given.maybe("text")? {
            Some(text) => words.extend(["--text".to_string(), text]),
            None => return Err("wait: until \"text\" needs the text to wait for, in text.".to_string()),
        },
        "quiet" => words.extend(["--quiet".to_string(), given.number("quiet")?.unwrap_or(2.0).to_string()]),
        "ended" => words.push("--ended".to_string()),
        "reply" => words.push("--reply".to_string()),
        other => return Err(format!("wait: until is \"text\", \"quiet\", \"ended\" or \"reply\", not \"{other}\".")),
    }
    // No more than the most: the result says how long was waited.
    let seconds = given.number("seconds")?.map(|seconds| seconds.min(MOST_WAIT));
    if let Some(seconds) = seconds {
        words.extend(["--seconds".to_string(), seconds.to_string()]);
    }
    Ok([words, vec!["--".to_string(), given.text("id")?]].concat())
}

/// The arguments one call gave, read by the tool's own table: a value of
/// the wrong kind, a missing one, or a name the tool does not take is a
/// sentence the model can put right.
struct Given<'a> {
    tool: &'a Offered,
    with: &'a Value,
}

impl Given<'_> {
    /// The arguments of a call, or why they cannot be the tool's.
    fn read<'a>(tool: &'a Offered, with: &'a Value) -> Result<Given<'a>, String> {
        let names: Vec<&str> = tool.takes.iter().map(|(name, ..)| *name).collect();
        let takes = if names.is_empty() { "nothing".to_string() } else { names.join(", ") };
        for name in with.as_object().into_iter().flat_map(|given| given.keys()) {
            if !names.contains(&name.as_str()) {
                return Err(format!("{}: it takes {takes}, and `{name}` is none of them.", tool.name));
            }
        }
        for (name, _, _, needed) in tool.takes {
            if *needed && with.get(name).is_none_or(Value::is_null) {
                return Err(format!("{}: it needs {name}. It takes {takes}.", tool.name));
            }
        }
        Ok(Given { tool, with })
    }

    /// The app's own tool of the same name, with what was given.
    fn as_a_call(&self) -> Result<Vec<String>, String> {
        if let Some((name, ..)) = self.tool.takes.iter().find(|(name, ..)| self.value(name).is_some_and(|value| !value.is_string())) {
            return Err(self.wrong(name, "a text"));
        }
        Ok(vec!["call".to_string(), self.tool.name.to_string(), self.with.to_string()])
    }

    /// A value that is not given, or given as null.
    fn value(&self, name: &str) -> Option<&Value> {
        self.with.get(name).filter(|value| !value.is_null())
    }

    fn wrong(&self, name: &str, kind: &str) -> String {
        format!("{}: {name} is {kind}.", self.tool.name)
    }

    /// A text value that must be given.
    fn text(&self, name: &str) -> Result<String, String> {
        self.maybe(name)?.ok_or_else(|| format!("{}: it needs {name}.", self.tool.name))
    }

    /// A text value, when it is given. A number is taken as its digits:
    /// models send both.
    fn maybe(&self, name: &str) -> Result<Option<String>, String> {
        match self.value(name) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text.clone())),
            Some(Value::Number(number)) => Ok(Some(number.to_string())),
            Some(_) => Err(self.wrong(name, "a text")),
        }
    }

    /// A flag and its value, when the value is given: `["--lines", "5"]`.
    fn flag(&self, flag: &str, name: &str) -> Result<Vec<String>, String> {
        Ok(match self.maybe(name)? {
            Some(value) => vec![flag.to_string(), value],
            None => Vec::new(),
        })
    }

    /// A number, when it is given, as a number or as its digits.
    fn number(&self, name: &str) -> Result<Option<f64>, String> {
        match self.value(name) {
            None => Ok(None),
            Some(Value::Number(number)) => Ok(number.as_f64()),
            Some(Value::String(text)) => text.trim().parse().map(Some).map_err(|_| self.wrong(name, "a number")),
            Some(_) => Err(self.wrong(name, "a number")),
        }
    }

    /// A yes or no; left out is no.
    fn yes(&self, name: &str) -> Result<bool, String> {
        match self.value(name) {
            None => Ok(false),
            Some(Value::Bool(yes)) => Ok(*yes),
            Some(Value::String(text)) if text == "true" || text == "false" => Ok(text == "true"),
            Some(_) => Err(self.wrong(name, "true or false")),
        }
    }

    /// A list of texts; one text alone is a list of one.
    fn texts(&self, name: &str) -> Result<Vec<String>, String> {
        match self.value(name) {
            Some(Value::String(one)) => Ok(vec![one.clone()]),
            Some(Value::Array(all)) if all.iter().all(Value::is_string) && !all.is_empty() => Ok(all.iter().filter_map(Value::as_str).map(str::to_string).collect()),
            _ => Err(self.wrong(name, "a list of names, one at least")),
        }
    }
}

/// The server, with its tools as the protocol lists them.
pub fn server() -> Server {
    // (Which kinds there are is said where they are declared.)
    let kinds = kinds::EVERY.iter().map(|kind| kind.name).collect::<Vec<_>>().join(", ");
    let tools = TOOLS.iter().map(|tool| {
        let mut properties = serde_json::Map::new();
        for (name, kind, about, _) in tool.takes {
            let mut property = json!({ "type": kind, "description": about.replace("{kinds}", &kinds) });
            if *kind == "array" {
                property["items"] = json!({ "type": "string" });
            }
            properties.insert(name.to_string(), property);
        }
        let required: Vec<&str> = tool.takes.iter().filter(|(.., needed)| *needed).map(|(name, ..)| *name).collect();
        Tool::new(tool.name, tool.about, json!({ "type": "object", "properties": properties, "required": required }))
    });
    Server { name: "dry".to_string(), version: env!("CARGO_PKG_VERSION").to_string(), instructions: INSTRUCTIONS.to_string(), tools: tools.collect() }
}

/// Do one call for the host of `folder`: the command the tool is, carried
/// out as the command line carries it out, and what it printed.
pub fn call(folder: &Path, tool: &str, with: &Value) -> Outcome {
    Outcome::of(done(folder, tool, with))
}

fn done(folder: &Path, tool: &str, with: &Value) -> Result<String, String> {
    // (The server has refused a name that is not in the table already.)
    let offered = TOOLS.iter().find(|offered| offered.name == tool).ok_or_else(|| format!("{tool}: no tool by that name."))?;
    let words = (offered.words)(&Given::read(offered, with)?)?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    // Read as the same words typed after `dry` are: every check of an id,
    // a key's name or a number is the command line's own.
    let command = parse::parse(&words).map_err(|wrong| format!("{tool}: {}", wrong.sentence))?;
    // Only the commands of the table, whatever the words came to.
    let is_of_the_apps = matches!(&command, Command::Call { tool: called, .. } if called == tool);
    if !is_of_the_apps && !matches!(command, Command::New { .. } | Command::Ls { .. } | Command::Send { .. } | Command::Key { .. } | Command::Read { .. } | Command::Wait { .. } | Command::Stop { .. }) {
        return Err(format!("{tool}: that is not something this server does."));
    }
    match is_of_the_apps {
        true => model::runs_unasked(state::open(folder)?.as_ref(), tool, with)?,
        false => closed(folder, tool, with["id"].as_str().unwrap_or_default())?,
    }
    let (mut result, mut notes) = (Vec::new(), Vec::new());
    let came = ask_the_host(&command, folder, &mut Says { result: &mut result, notes: &mut notes });
    let (result, notes) = (text_of(&result), text_of(&notes));
    match came {
        Ok(()) => Ok(joined(&[&result, &notes]).unwrap_or_else(|| "Done.".to_string())),
        Err(failed) => Err(joined(&[&result, &failed.sentence, &notes]).unwrap_or_else(|| format!("{tool}: it did not work."))),
    }
}

/// Refused, when the person closed the app's own tool for the same to every
/// agent (the page Permissions). One made to ask is not asked about here:
/// the person gave this server to that program themself.
fn closed(folder: &Path, tool: &str, id: &str) -> Result<(), String> {
    let store = state::open(folder)?;
    let is_session = crate::sessions::read(store.as_ref(), id).is_ok();
    let own = match (tool, is_session) {
        ("start_session", _) => "start_session",
        ("start_instance", _) => "start_instance",
        ("read", true) => "read_session",
        ("send", false) => "say_to_instance",
        ("stop", true) => "stop_session",
        ("stop", false) => "stop_instance",
        // Typing into a session is no tool of the app's own.
        _ => return Ok(()),
    };
    match Marks::read(store.as_ref()).of(own) {
        May::Person => Err(format!("{tool}: not done. The person keeps this to themself (the page Permissions, {own}). Say what you wanted done, and they can do it in the app.")),
        May::Open | May::Asks => Ok(()),
    }
}

/// What a command wrote, as text without the line break at its end.
fn text_of(written: &[u8]) -> String {
    String::from_utf8_lossy(written).trim_end().to_string()
}

/// The parts that say something, a line each; `None` when none does.
fn joined(parts: &[&str]) -> Option<String> {
    let said: Vec<&str> = parts.iter().copied().filter(|part| !part.is_empty()).collect();
    (!said.is_empty()).then(|| said.join("\n"))
}

/// Be the server: answer each line of `input` on `output`, until the
/// input ends. Every call is for the host of `folder`.
pub fn serve(folder: &Path, input: impl BufRead, mut output: impl Write) -> i32 {
    let server = server();
    for line in input.lines() {
        // An input that cannot be read any more is its end.
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Some(answer) = server.hear(&line, &mut |tool, with| call(folder, tool, with)) else { continue };
        // Whoever read the answers went away: there is nobody to serve.
        if writeln!(output, "{answer}").and_then(|()| output.flush()).is_err() {
            break;
        }
    }
    DONE
}

/// `dry mcp`: serve on this program's stdin and stdout, for the state
/// folder here, or in `from` when it is given.
pub fn run(from: Option<&str>, folder: &Path) -> i32 {
    if let Some(from) = from
        && let Err(problem) = std::env::set_current_dir(from)
    {
        eprintln!("dry mcp: --in {from}: the folder cannot be entered: {problem}.");
        return REFUSED;
    }
    serve(folder, std::io::stdin().lock(), std::io::stdout().lock())
}

/// `dry mcp --config`: what to add to an agent's settings so it starts
/// this server. Printed, never installed: the settings are the person's.
pub fn config(from: Option<&str>) -> String {
    let program = std::env::current_exe().ok().and_then(|path| path.to_str().map(str::to_string)).unwrap_or_else(|| "dry".to_string());
    let here = from.map(std::path::PathBuf::from).or_else(|| std::env::current_dir().ok());
    let here = here.and_then(|folder| std::fs::canonicalize(folder).ok()).and_then(|folder| folder.to_str().map(str::to_string)).unwrap_or_else(|| ".".to_string());
    // (JSON's way to write a text is also TOML's, for these.)
    let (program_text, here_text) = (json!(program).to_string(), json!(here).to_string());
    [
        format!("dry mcp is an MCP server on stdin and stdout, for the host of {here}/state."),
        "Add it to an agent yourself; nothing is installed for you.".to_string(),
        String::new(),
        "Claude Code, in one command:".to_string(),
        format!("  claude mcp add dry -- {program_text} mcp --in {here_text}"),
        "or in a project's .mcp.json:".to_string(),
        format!("  {{ \"mcpServers\": {{ \"dry\": {{ \"command\": {program_text}, \"args\": [\"mcp\", \"--in\", {here_text}] }} }} }}"),
        String::new(),
        "Codex, in one command:".to_string(),
        format!("  codex mcp add dry -- {program_text} mcp --in {here_text}"),
        "or in ~/.codex/config.toml:".to_string(),
        "  [mcp_servers.dry]".to_string(),
        format!("  command = {program_text}"),
        format!("  args = [\"mcp\", \"--in\", {here_text}]"),
        String::new(),
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is told of the server stays what it is: `dry help mcp` names each tool, and `list` each kind.
    #[test]
    fn the_help_names_every_tool_and_the_list_every_kind() {
        let said = super::super::help::of("mcp");
        let named = said.split_once("these tools: ").and_then(|(_, rest)| rest.split_once('.')).map(|(names, _)| names).unwrap();
        assert_eq!(named.split(", ").collect::<Vec<_>>(), TOOLS.iter().map(|tool| tool.name).collect::<Vec<_>>());
        let server = server();
        let list = server.tools.iter().find(|tool| tool.name == "list").unwrap();
        let about = list.schema["properties"]["kind"]["description"].as_str().unwrap();
        let named = about.split_once("keeps: ").and_then(|(_, rest)| rest.split_once(';')).map(|(names, _)| names).unwrap();
        assert_eq!(named.split(", ").collect::<Vec<_>>(), kinds::EVERY.iter().map(|kind| kind.name).collect::<Vec<_>>());
    }

    use dry_core::mcp::Message;
    use dry_core::terminal::keys;

    /// The words a tool's arguments come to.
    fn words(tool: &str, with: Value) -> Result<Vec<String>, String> {
        let offered = TOOLS.iter().find(|offered| offered.name == tool).unwrap();
        (offered.words)(&Given::read(offered, &with)?)
    }

    fn command(tool: &str, with: Value) -> Command {
        let words = words(tool, with).unwrap();
        parse::parse(&words.iter().map(String::as_str).collect::<Vec<&str>>()).unwrap_or_else(|wrong| panic!("{}", wrong.sentence))
    }

    /// The list is the contract: these names, in this order, and no other.
    #[test]
    fn the_server_offers_eleven_tools_and_none_that_changes_what_the_person_set_up() {
        let server = server();
        let names: Vec<&str> = server.tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["start_session", "list", "send", "key", "read", "wait", "stop", "start_instance", "save", "set", "remove"]);
        for left_out in ["quit", "rm", "remove_session", "call", "serve", "pair", "pair_device", "forget_device", "save_model", "keep_model", "answer", "answer_instance", "allow_typing", "allow_starting", "set_agents_work", "web", "fetch_web_client", "web_client"] {
            assert!(!names.contains(&left_out), "{left_out}");
        }
        assert_eq!((server.name.as_str(), server.version.as_str()), ("dry", env!("CARGO_PKG_VERSION")));
    }

    /// The description is what an agent's model knows of a tool: each says
    /// what it does, when to use it and what comes back, in a few sentences,
    /// and describes every value it takes.
    #[test]
    fn every_tool_says_what_it_does_when_to_use_it_and_what_each_value_is() {
        for tool in server().tools {
            let sentences = tool.description.matches(". ").count() + 1;
            assert!((2..=5).contains(&sentences), "{}: {sentences} sentences", tool.name);
            assert!(tool.description.contains("Use it"), "{}: when to use it", tool.name);
            assert!(tool.description.chars().count() <= dry_core::mcp::MOST_ABOUT, "{}: longer than dry itself would show a model", tool.name);
            assert_eq!(tool.schema["type"], "object");
            for (name, property) in tool.schema["properties"].as_object().unwrap() {
                assert!(property["description"].as_str().is_some_and(|about| about.len() > 10), "{}.{name}", tool.name);
                assert!(["string", "boolean", "integer", "number", "array"].contains(&property["type"].as_str().unwrap()), "{}.{name}", tool.name);
            }
            for needed in tool.schema["required"].as_array().unwrap() {
                assert!(tool.schema["properties"].get(needed.as_str().unwrap()).is_some(), "{}: {needed}", tool.name);
            }
        }
        // The key names said to a model are the ones the command line takes.
        let keys_said = server().tools[3].schema["properties"]["keys"]["description"].as_str().unwrap().to_string();
        assert!(keys_said.contains(keys::NAMES.split("; each").next().unwrap()), "{keys_said}");
        assert!(INSTRUCTIONS.contains("you cannot answer for them"));
    }

    #[test]
    fn each_tool_is_one_command_of_the_command_line_read_by_its_own_parser() {
        use super::super::parse::What;
        use dry_core::remote::Until;
        use std::time::Duration;
        let session = |kind: &str, folder: Option<&str>| Command::New { what: What::Session { kind: kind.into(), folder: folder.map(str::to_string) }, json: false };
        assert_eq!(command("start_session", json!({ "kind": "shell" })), session("shell", None));
        assert_eq!(command("start_session", json!({ "kind": "claude", "folder": "~/notes" })), session("claude", Some("~/notes")));
        assert_eq!(command("list", json!({})), Command::Ls { json: false });
        assert_eq!(command("send", json!({ "id": "shell-1", "text": "echo hi" })), Command::Send { id: "shell-1".into(), text: "echo hi".into(), no_return: false, json: false });
        // A text that looks like a flag is a text, and so is one that asks for help.
        for text in ["--version", "--help", "-h", "--json", "--"] {
            assert_eq!(command("send", json!({ "id": "shell-1", "text": text, "no_return": true })), Command::Send { id: "shell-1".into(), text: text.into(), no_return: true, json: false });
        }
        assert_eq!(command("key", json!({ "id": "shell-1", "keys": ["ctrl-c", "enter"] })), Command::Key { id: "shell-1".into(), bytes: vec![0x03, 0x0d], json: false });
        assert_eq!(command("key", json!({ "id": "shell-1", "keys": "esc" })), Command::Key { id: "shell-1".into(), bytes: vec![0x1b], json: false });
        assert_eq!(command("read", json!({ "id": "helper-1", "lines": 5 })), Command::Read { id: "helper-1".into(), lines: Some(5), json: false });
        assert_eq!(command("read", json!({ "id": "shell-1" })), Command::Read { id: "shell-1".into(), lines: None, json: false });
        // An id that looks like a flag is an id (one nothing has), never the command's help.
        assert_eq!(command("read", json!({ "id": "--help" })), Command::Read { id: "--help".into(), lines: None, json: false });
        let wait = |until: Until, seconds: f64| Command::Wait { id: "shell-1".into(), until, seconds, json: false };
        assert_eq!(command("wait", json!({ "id": "shell-1", "until": "text", "text": "--done--", "seconds": 60 })), wait(Until::Text("--done--".into()), 60.0));
        assert_eq!(command("wait", json!({ "id": "shell-1", "until": "quiet" })), wait(Until::Quiet(Duration::from_secs(2)), 30.0));
        assert_eq!(command("wait", json!({ "id": "shell-1", "until": "quiet", "quiet": 0.5, "seconds": "5" })), wait(Until::Quiet(Duration::from_millis(500)), 5.0));
        assert_eq!(command("wait", json!({ "id": "shell-1", "until": "ended" })), wait(Until::Ended, 30.0));
        assert_eq!(command("wait", json!({ "id": "shell-1", "until": "reply", "seconds": 86400 })), wait(Until::Reply, MOST_WAIT), "no longer than the most");
        assert_eq!(command("stop", json!({ "id": "helper-1" })), Command::Stop { id: "helper-1".into(), json: false });
        let instance = |engine: &str, say: Option<&str>, folder: Option<&str>| Command::New { what: What::Instance { engine: engine.into(), say: say.map(str::to_string), folder: folder.map(str::to_string), mode: None }, json: false };
        assert_eq!(command("start_instance", json!({})), instance("helper", None, None));
        assert_eq!(command("start_instance", json!({ "engine": "builder", "say": "--help me", "folder": "/tmp/w" })), instance("builder", Some("--help me"), Some("/tmp/w")));
    }

    #[test]
    fn a_call_with_wrong_values_is_a_sentence_the_model_can_put_right() {
        let refused = |tool: &str, with: Value| done(Path::new("/nonexistent/dry-mcp-test"), tool, &with).unwrap_err();
        assert_eq!(refused("send", json!({ "id": "shell-1" })), "send: it needs text. It takes id, text, no_return.");
        assert_eq!(refused("send", json!({ "id": "shell-1", "text": "ls", "enter": true })), "send: it takes id, text, no_return, and `enter` is none of them.");
        assert_eq!(refused("list", json!({ "all": true })), "list: it takes kind, and `all` is none of them.");
        assert_eq!(refused("send", json!({ "id": "shell-1", "text": ["ls"] })), "send: text is a text.");
        assert_eq!(refused("send", json!({ "id": "shell-1", "text": "ls", "no_return": "maybe" })), "send: no_return is true or false.");
        assert_eq!(refused("key", json!({ "id": "shell-1", "keys": [] })), "key: keys is a list of names, one at least.");
        assert_eq!(refused("key", json!({ "id": "shell-1", "keys": ["hyper-x"] })).split(" A key is one of").next().unwrap(), "key: `hyper-x` is no key.");
        assert_eq!(refused("read", json!({ "id": "Shell 1" })), "read: `Shell 1` is not an id: an id is 1 to 40 of a-z, 0-9 and -, as shell-1.");
        assert_eq!(refused("read", json!({ "id": "shell-1", "lines": 0 })), "read: --lines takes a number of lines, 1 or more: `0` is none.");
        assert_eq!(refused("wait", json!({ "id": "shell-1", "until": "text" })), "wait: until \"text\" needs the text to wait for, in text.");
        assert_eq!(refused("wait", json!({ "id": "shell-1", "until": "done" })), "wait: until is \"text\", \"quiet\", \"ended\" or \"reply\", not \"done\".");
        assert_eq!(refused("wait", json!({ "id": "shell-1", "until": "ended", "seconds": "soon" })), "wait: seconds is a number.");
        // A tool that is not in the table is not done, whatever it is called.
        assert_eq!(refused("quit", json!({})), "quit: no tool by that name.");
    }

    #[test]
    fn what_the_person_closed_to_agents_is_closed_here_too() {
        let folder = std::env::temp_dir().join(format!("dry-mcp-closed-{}", std::process::id()));
        let store = state::open(&folder).unwrap();
        let mark = |tool: &str, mark: &str| crate::tools::call(store.as_ref(), "set_mark", json!({ "tool": tool, "mark": mark })).unwrap();
        for tool in ["start_session", "start_instance", "say_to_instance", "stop_instance"] {
            mark(tool, "never");
        }
        let calls = [("start_session", json!({ "kind": "shell" })), ("start_instance", json!({})), ("send", json!({ "id": "helper-1", "text": "Go" })), ("stop", json!({ "id": "helper-1" }))];
        for (tool, with) in calls {
            let why = done(&folder, tool, &with).unwrap_err();
            assert!(why.starts_with(&format!("{tool}: not done. The person keeps this to themself")), "{why}");
        }
        assert!(closed(&folder, "list", "").is_ok() && closed(&folder, "read", "helper-1").is_ok());
        mark("start_session", "asks");
        assert!(closed(&folder, "start_session", "").is_ok());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The whole protocol over the pipes it is given, with no host: the
    /// greeting, the list, and a tool that refuses because nothing runs.
    #[test]
    fn it_answers_each_line_on_its_output_and_nothing_else_is_written_there() {
        let folder = std::env::temp_dir().join(format!("dry-mcp-serve-none-{}", std::process::id()));
        let input = [
            Message::request(1, "initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "0" } })),
            Message::notification("notifications/initialized"),
            String::new(),
            Message::request(2, "tools/list", Value::Null),
            Message::request(3, "tools/call", json!({ "name": "list", "arguments": {} })),
            Message::request(4, "tools/call", json!({ "name": "quit", "arguments": {} })),
            "not json".to_string(),
        ]
        .join("\n");
        let mut output = Vec::new();
        assert_eq!(serve(&folder, input.as_bytes(), &mut output), DONE);
        let lines: Vec<Value> = String::from_utf8(output).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
        assert_eq!(lines.len(), 5, "one line for each request and for the line that was none; none for the notification");
        assert_eq!(lines[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(lines[0]["result"]["serverInfo"]["name"], "dry");
        assert_eq!(lines[1]["result"]["tools"].as_array().unwrap().len(), 11);
        // With no host, a tool that only looks refuses, as `dry ls` does, and says what to do.
        assert_eq!(lines[2]["result"]["isError"], true);
        assert_eq!(lines[2]["result"]["content"][0]["text"], format!("No host runs the state in {}. Start one with `dry serve`, or in the background with `dry serve --detached`.", folder.display()));
        assert_eq!(lines[3]["error"]["message"], "Unknown tool: quit. The tools are: start_session, list, send, key, read, wait, stop, start_instance, save, set, remove.");
        assert_eq!(lines[4]["error"]["code"], -32700);
        assert!(!folder.exists(), "refusing leaves nothing behind");
    }

    #[test]
    fn the_settings_to_add_name_this_program_and_the_folder_and_are_only_printed() {
        let config = config(Some("/tmp"));
        let folder = std::fs::canonicalize("/tmp").unwrap();
        let program = std::env::current_exe().unwrap();
        assert!(config.contains(&format!("claude mcp add dry -- \"{}\" mcp --in \"{}\"", program.display(), folder.display())), "{config}");
        assert!(config.contains(&format!("codex mcp add dry -- \"{}\" mcp --in \"{}\"", program.display(), folder.display())), "{config}");
        assert!(config.contains("[mcp_servers.dry]") && config.contains("\"mcpServers\": { \"dry\": {"), "{config}");
        // The JSON line is JSON, and the TOML lines are what they say.
        let json_line = config.lines().find(|line| line.trim_start().starts_with("{ \"mcpServers\"")).unwrap();
        let read: Value = serde_json::from_str(json_line.trim()).unwrap();
        assert_eq!(read["mcpServers"]["dry"]["args"], json!(["mcp", "--in", folder.to_str().unwrap()]));
    }
}
