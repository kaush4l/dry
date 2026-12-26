//! A machine: where an engine's tools take effect. Every tool asks its
//! machine for one small thing at a time, and the machine answers.
//!
//! ```text
//!   read, write, edit ──► MachineFolder ──► Ask::Read, Ask::Write, Ask::List, Ask::Find ─┐
//!   list-files        ────────────────────► Ask::List ──────────────────────────────────┤
//!   run-command       ────────────────────► Ask::Run  ──────────────────────────────────┤
//!   a terminal pane   ────────────────────► Ask::Open, Type, Take, Resize, Close ───────┤
//!   an MCP server     ────────────────────► Ask::Start, Tell, Listen, Kill ─────────────┤
//!                                                                                        ▼
//!                                                     a machine answers: Answer (or Refused, with why)
//! ```
//!
//! The tools are the same wherever an instance runs. Only the machine
//! differs, and the instance's `Mode` names it:
//!
//! | mode     | the machine                         | how an ask is answered |
//! |----------|-------------------------------------|------------------------|
//! | native   | the computer the app runs on        | at once: `Machine::answer` (`NativeMachine`, in dry-agent) |
//! | embedded | a Linux kernel inside a browser page | awaited, through JavaScript |
//! | connect  | another dry, over the network       | a session's terminal only: its asks are answered from that dry's stream, and what is typed is sent to it (`RemoteMachine`, in dry-client). Files and commands are refused: not built, and that dry has no route for them |
//!
//! That is why an `Ask` and an `Answer` are plain data and not a call: the
//! same ask can be answered here and now, awaited in a page, or written as
//! JSON and sent to another dry. As JSON:
//!
//! ```json
//! { "ask": "run", "command": "wc -l notes.txt" }
//! { "answer": "ran", "output": "       3 notes.txt\n", "ended": { "code": 0 } }
//! ```
//!
//! Something new a machine can do is a new kind of `Ask` and of `Answer`;
//! a machine that does not do it answers `Refused`. A terminal that stays
//! open came this way (`machine/terminals.rs` says how its asks fit
//! together): it is opened, typed into, resized and closed, and what its
//! program wrote is taken by asking, since a machine never speaks first.
//! Its bytes are not always text, so in JSON they are base64
//! (`machine/bytes.rs`):
//!
//! ```json
//! { "ask": "open", "command": ["claude"], "columns": 80, "lines": 24 }
//! { "answer": "opened", "terminal": 1 }
//! { "ask": "type", "terminal": 1, "bytes": "bHMK" }
//! { "answer": "typed" }
//! { "ask": "take", "terminal": 1 }
//! { "answer": "took", "bytes": "bm90ZXMudHh0DQo=" }
//! ```
//!
//! A program that stays with plain pipes came the same way
//! (`machine/piped.rs`): it is started under a name, told a line, listened
//! to for a line, and killed. An MCP server is run so, where the instance's
//! other work runs:
//!
//! ```json
//! { "ask": "start", "program": "mcp-calc", "command": "python3 calc.py" }
//! { "answer": "started", "process": 4711 }
//! { "ask": "tell", "program": "mcp-calc", "line": "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}" }
//! { "answer": "told" }
//! { "ask": "listen", "program": "mcp-calc" }
//! { "answer": "line", "line": "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"tools\":[]}}" }
//! ```
//!
//! (Java: `Machine` is an interface with one method. `MachineFolder` is an
//! adapter: it implements the `Folder` interface by asking a `Machine`, so
//! the three file tools, written for a `Folder`, work on any machine.
//! `MemoryMachine` is the class the tests use.)

pub(crate) mod bytes;
pub mod piped;
pub mod terminals;

use crate::engine::{Folder, MemoryFolder};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
pub use piped::PipedProgram;
pub use terminals::OpenTerminal;

/// Where an instance's tools take effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// On the computer the app itself runs on, in a folder there, with the
    /// person's own rights. A desktop only: so a command asks the person first.
    Native,
    /// In a Linux kernel of the instance's own, compiled to WebAssembly and
    /// kept in the page. It reaches nothing outside itself, so nobody is asked.
    Embedded,
    /// On another dry, reached over the network. Built for a session's
    /// terminal: it runs there, and is shown and typed into here, as by a
    /// remote control. An instance's tools do not take effect there yet.
    Connect,
}

impl Mode {
    /// Every mode, for a test or a list that goes through them all.
    pub const ALL: [Mode; 3] = [Mode::Native, Mode::Embedded, Mode::Connect];
}

/// One thing asked of a machine. A path is relative to the machine's work
/// folder, as a `Folder`'s paths are: `notes.txt`, `src/main.rs`.
// (`tag = "ask"`: in JSON the kind is a field, `{"ask":"read","path":"a.txt"}`.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
    /// The names directly inside a folder (`""`: the work folder).
    /// Answered with `Names`.
    List { path: String },
    /// A file's text. Answered with `Text`.
    Read { path: String },
    /// Make or replace a file, and the folders on the way to it. Answered
    /// with `Written`.
    Write { path: String, text: String },
    /// Whether anything is at a path, and the one name the machine knows
    /// that file by. Answered with `Found`.
    Find { path: String },
    /// Run one shell command in the work folder, and wait for it to end.
    /// Answered with `Ran`.
    Run { command: String },
    /// Open a terminal that stays open, and start a program in it.
    /// `command` is the program, then its arguments; none at all is the
    /// machine's login shell. `columns` and `lines` are the terminal's size.
    /// `folder` is where the program starts: a path under the work folder,
    /// or `None` for the work folder itself. Answered with `Opened`.
    Open {
        #[serde(default)]
        command: Vec<String>,
        columns: u16,
        lines: u16,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
    },
    /// Write bytes to a terminal, as its keyboard does: what the person
    /// typed. Answered with `Typed`.
    Type {
        terminal: u32,
        #[serde(with = "bytes")]
        bytes: Vec<u8>,
    },
    /// Give what a terminal's program wrote since the take before, and how
    /// the program ended once it has. A host asks this again and again to
    /// follow a terminal. Answered with `Took`.
    Take { terminal: u32 },
    /// Give a terminal a new size; its program is told. Answered with `Resized`.
    Resize { terminal: u32, columns: u16, lines: u16 },
    /// Close a terminal: its program is killed, and its number names
    /// nothing any more. Answered with `Closed`.
    Close { terminal: u32 },
    /// The terminals that are open on this machine. Answered with `Terminals`.
    Terminals,
    /// Start a program that stays, with plain pipes for its input and
    /// output (no terminal), and keep it under the name `program`.
    /// `command` is one shell command, started in the work folder.
    /// `passes` are the names of the environment variables it is given
    /// beside the plain ones every command gets: names only, never a
    /// value. Refused while a program still runs by that name; one that
    /// ended gives its name up. Answered with `Started`.
    Start {
        program: String,
        command: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        passes: Vec<String>,
    },
    /// Write one line to a kept program's input; the line break is added.
    /// Answered with `Told`.
    Tell { program: String, line: String },
    /// Give the next line a kept program wrote to its output, waiting for
    /// it. Answered with `Line`, or with `Over` once the program has ended
    /// and every line it wrote was given.
    Listen { program: String },
    /// End a kept program, and whatever it started: its name names nothing
    /// any more. Answered with `Killed`.
    Kill { program: String },
    /// The programs this machine keeps. Answered with `Piped`.
    Piped,
}

impl Ask {
    /// Whether this asks about a terminal that stays open, so a machine
    /// sends it to whatever keeps its terminals.
    pub fn is_about_a_terminal(&self) -> bool {
        matches!(self, Ask::Open { .. } | Ask::Type { .. } | Ask::Take { .. } | Ask::Resize { .. } | Ask::Close { .. } | Ask::Terminals)
    }

    /// Whether this asks about a program kept with plain pipes, so a
    /// machine sends it to whatever keeps those.
    pub fn is_about_a_piped_program(&self) -> bool {
        matches!(self, Ask::Start { .. } | Ask::Tell { .. } | Ask::Listen { .. } | Ask::Kill { .. } | Ask::Piped)
    }
}

/// What a machine answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answer {
    /// The names in the folder, a folder's own name ending in `/`.
    Names { names: Vec<String> },
    /// The file's text.
    Text { text: String },
    /// The file was written.
    Written,
    /// Whether something is there (even what cannot be read as text), and
    /// the path's one name: two ways to write one path give the same name.
    Found { there: bool, name: String },
    /// The command ran: its output and errors together, in the order they
    /// came, and how it ended.
    Ran { output: String, ended: Ended },
    /// The terminal is open, and this is its number on this machine.
    Opened { terminal: u32 },
    /// The bytes were given to the terminal's program.
    Typed,
    /// What the terminal's program wrote since the take before: every
    /// byte, exactly. `dropped` is how many bytes before these were lost,
    /// because the program wrote more than the machine keeps between two
    /// takes: the screen is then no longer whole. `ended` is how the
    /// program ended; it comes once, with or after the last bytes.
    Took {
        #[serde(with = "bytes")]
        bytes: Vec<u8>,
        #[serde(default, skip_serializing_if = "is_zero")]
        dropped: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ended: Option<Ended>,
    },
    /// The terminal has its new size.
    Resized,
    /// The terminal is closed, and its program killed.
    Closed,
    /// The open terminals, in the order they were opened.
    Terminals { terminals: Vec<OpenTerminal> },
    /// The program runs, and this is its process id on this machine.
    Started { process: u32 },
    /// The line was written to the program's input.
    Told,
    /// The next line the program wrote, without its line break.
    Line { line: String },
    /// The program has ended and every line it wrote was given: how it
    /// ended, and the last of what it wrote to its errors, which often
    /// says why.
    Over {
        ended: Ended,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        errors: String,
    },
    /// The program is ended, and its name names nothing.
    Killed,
    /// The kept programs, in the order they were started.
    Piped { programs: Vec<PipedProgram> },
    /// The machine did not do it, and why, in a sentence the model reads.
    Refused { why: String },
}

/// Whether a count is 0, so it is left out of the JSON.
// (serde hands a field to `skip_serializing_if` by reference: `&u64`.)
fn is_zero(count: &u64) -> bool {
    *count == 0
}

/// How a command ended.
// (In JSON: `{"code":0}`, `"signal"`, `"stopped"`.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// It ended by itself, with this exit code. 0 means it worked.
    Code(i32),
    /// A signal ended it (`kill`, a crash).
    Signal,
    /// The person stopped it.
    Stopped,
}

impl Ended {
    /// The last line of a command's result, saying how it ended: `[exit 0]`.
    pub fn line(self) -> String {
        match self {
            Ended::Code(code) => format!("[exit {code}]"),
            Ended::Signal => "[stopped by a signal]".to_string(),
            Ended::Stopped => "[stopped by the person]".to_string(),
        }
    }

    /// Whether the command worked: it ended by itself, with exit code 0.
    pub fn worked(self) -> bool {
        self == Ended::Code(0)
    }
}

/// A machine that answers at once: the call returns when the thing is done.
/// A machine that cannot (a page waits on JavaScript, a client on the
/// network) takes the same `Ask` and gives the same `Answer`, awaited.
// (`: Send`: a machine may be handed to another thread, as a folder may.)
pub trait Machine: Send {
    /// Do what is asked, and say what came of it. Never fails: what could
    /// not be done is the answer `Refused`.
    fn answer(&mut self, ask: Ask) -> Answer;
}

/// Answer an ask about files from a `Folder`; an ask for anything else is
/// refused. Every machine whose files are a `Folder` answers its file asks
/// with this, so they all say the same words.
pub fn answer_from_folder(folder: &mut dyn Folder, ask: Ask) -> Answer {
    let refused = |why: String| Answer::Refused { why };
    match ask {
        Ask::List { path } => match folder.names(&path) {
            Some(names) => Answer::Names { names },
            None => refused(why_not_listed(folder, &path)),
        },
        Ask::Read { path } => match folder.read(&path) {
            Ok(text) => Answer::Text { text },
            Err(why) => refused(why),
        },
        Ask::Write { path, text } => match folder.write(&path, &text) {
            Ok(()) => Answer::Written,
            Err(why) => refused(why),
        },
        Ask::Find { path } => match folder.one_name(&path) {
            Ok(name) => Answer::Found { there: folder.is_there(&path), name },
            Err(why) => refused(why),
        },
        Ask::Run { .. } => refused("Only files are here: no command can be run.".to_string()),
        Ask::Open { .. } | Ask::Type { .. } | Ask::Take { .. } | Ask::Resize { .. } | Ask::Close { .. } | Ask::Terminals => terminals::none_here(),
        Ask::Start { .. } | Ask::Tell { .. } | Ask::Listen { .. } | Ask::Kill { .. } | Ask::Piped => piped::none_here(),
    }
}

/// Why a terminal cannot start in a folder, if it cannot: the path is
/// refused, or no folder is there. `None`: it can.
pub fn why_not_a_start(folder: &dyn Folder, path: &str) -> Option<String> {
    match folder.names(path) {
        Some(_) => None,
        None => Some(why_not_listed(folder, path)),
    }
}

/// Why a path has no names to list: it is refused, it is a file, or
/// nothing is there.
fn why_not_listed(folder: &dyn Folder, path: &str) -> String {
    match folder.one_name(path) {
        Err(why) => why,
        Ok(_) if folder.is_there(path) => format!("{path} is not a folder."),
        Ok(_) => format!("{path}: no such folder."),
    }
}

/// Why an answer is not the one an ask is answered with: the machine's own
/// reason when it refused; else that the answer does not fit, which only a
/// machine that is wrong gives.
pub fn why_not(answer: Answer) -> String {
    match answer {
        Answer::Refused { why } => why,
        other => format!("The machine answered something that was not asked for: {other:?}"),
    }
}

/// A machine's files, as a `Folder`: each method is one ask. The three file
/// tools are given this, and so work on any machine.
// (`RefCell`: `Folder::read` only borrows `&self`, while a machine is asked
// through `&mut`; the cell hands out the `&mut` for the length of one ask.)
pub struct MachineFolder<'a> {
    machine: RefCell<&'a mut dyn Machine>,
}

impl<'a> MachineFolder<'a> {
    /// The files of this machine.
    pub fn new(machine: &'a mut dyn Machine) -> MachineFolder<'a> {
        MachineFolder { machine: RefCell::new(machine) }
    }

    /// Ask the machine one thing.
    // (`borrow_mut`: take the cell's `&mut` until this line ends. Nothing
    // else holds it then, because a machine never calls back into its folder.)
    fn ask(&self, ask: Ask) -> Answer {
        self.machine.borrow_mut().answer(ask)
    }
}

impl Folder for MachineFolder<'_> {
    fn read(&self, path: &str) -> Result<String, String> {
        match self.ask(Ask::Read { path: path.to_string() }) {
            Answer::Text { text } => Ok(text),
            other => Err(why_not(other)),
        }
    }

    fn write(&mut self, path: &str, text: &str) -> Result<(), String> {
        match self.ask(Ask::Write { path: path.to_string(), text: text.to_string() }) {
            Answer::Written => Ok(()),
            other => Err(why_not(other)),
        }
    }

    /// `None` for a path that is not a folder, as the trait promises. The
    /// read that follows a `None` gives the reason.
    fn names(&self, path: &str) -> Option<Vec<String>> {
        match self.ask(Ask::List { path: path.to_string() }) {
            Answer::Names { names } => Some(names),
            _ => None,
        }
    }

    fn is_there(&self, path: &str) -> bool {
        matches!(self.ask(Ask::Find { path: path.to_string() }), Answer::Found { there: true, .. })
    }

    fn one_name(&self, path: &str) -> Result<String, String> {
        match self.ask(Ask::Find { path: path.to_string() }) {
            Answer::Found { name, .. } => Ok(name),
            other => Err(why_not(other)),
        }
    }
}

/// What a `MemoryMachine` does for a command: given the command and the
/// machine's files, it says the output and how the command ended.
// (`Box<dyn FnMut ..>`: a function of any kind, kept on the heap; as a Java
// `BiFunction` field.)
type Shell = Box<dyn FnMut(&str, &mut MemoryFolder) -> (String, Ended) + Send>;

/// A machine kept in memory: its files are a `MemoryFolder`, a command is
/// answered by a function the test gives, and its terminals and its kept
/// programs are scripted by the test. The tests' machine: no disk, no
/// shell, no real terminal and no real program are needed.
#[derive(Default)]
pub struct MemoryMachine {
    pub folder: MemoryFolder,
    /// What answers a command; `None`: this machine runs none.
    shell: Option<Shell>,
    /// Its terminals, which the test scripts (`terminals.writes`, `.ends`)
    /// and looks into (`.terminal`); `None`: this machine has none.
    pub terminals: Option<terminals::Scripted>,
    /// Its programs with plain pipes, which behave as the test says
    /// (`with_programs`) and can be looked into (`.program`); `None`: this
    /// machine keeps none.
    pub programs: Option<piped::Scripted>,
}

impl MemoryMachine {
    /// A machine holding these files, that runs no command.
    pub fn holding(folder: MemoryFolder) -> MemoryMachine {
        MemoryMachine { folder, shell: None, terminals: None, programs: None }
    }

    /// The same machine, with terminals: each opens with no program behind
    /// it, and the test says what it wrote.
    pub fn with_terminals(mut self) -> MemoryMachine {
        self.terminals = Some(terminals::Scripted::default());
        self
    }

    /// The same machine, keeping programs with plain pipes: each behaves as
    /// this function says, given the command it was started with and a
    /// line it is told (`piped::Reaction`).
    pub fn with_programs(mut self, behaviour: impl FnMut(&str, &str) -> piped::Reaction + Send + 'static) -> MemoryMachine {
        self.programs = Some(piped::Scripted::behaving(behaviour));
        self
    }

    /// The same machine, answering each command with this function.
    pub fn running(mut self, shell: impl FnMut(&str, &mut MemoryFolder) -> (String, Ended) + Send + 'static) -> MemoryMachine {
        self.shell = Some(Box::new(shell));
        self
    }
}

impl Machine for MemoryMachine {
    fn answer(&mut self, ask: Ask) -> Answer {
        if ask.is_about_a_piped_program()
            && let Some(programs) = &mut self.programs
        {
            return programs.answer(ask);
        }
        match (ask, &mut self.shell, &mut self.terminals) {
            (Ask::Run { command }, Some(shell), _) => {
                let (output, ended) = shell(&command, &mut self.folder);
                Answer::Ran { output, ended }
            }
            (ask, _, Some(terminals)) if ask.is_about_a_terminal() => {
                // A terminal starts in a folder of this machine, as on a real one.
                if let Ask::Open { folder: Some(path), .. } = &ask
                    && let Some(why) = why_not_a_start(&self.folder, path)
                {
                    return Answer::Refused { why };
                }
                terminals.answer(ask)
            }
            (ask, _, _) => answer_from_folder(&mut self.folder, ask),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Call, Heard, Toolbox};
    use serde_json::{Value, json};

    fn folder() -> MemoryFolder {
        let mut folder = MemoryFolder::default();
        folder.write("notes.txt", "one\ntwo\nthree\n").unwrap();
        folder.write("src/main.rs", "fn main() {}\n").unwrap();
        folder
    }

    /// A machine whose only command counts the lines of a file: `wc -l notes.txt`.
    fn machine() -> MemoryMachine {
        MemoryMachine::holding(folder()).running(|command, folder| match command.strip_prefix("wc -l ") {
            Some(path) => match folder.read(path) {
                Ok(text) => (format!("{} {path}\n", text.lines().count()), Ended::Code(0)),
                Err(why) => (format!("wc: {why}\n"), Ended::Code(1)),
            },
            None => (format!("sh: {command}: not found\n"), Ended::Code(127)),
        })
    }

    #[test]
    fn an_ask_and_an_answer_travel_as_json_and_read_back_the_same() {
        let asks = [
            Ask::List { path: "src".into() },
            Ask::Read { path: "notes.txt".into() },
            Ask::Write { path: "a.txt".into(), text: "x\n".into() },
            Ask::Find { path: "./a.txt".into() },
            Ask::Run { command: "wc -l notes.txt".into() },
        ];
        for ask in asks {
            let sent = serde_json::to_string(&ask).unwrap();
            assert_eq!(serde_json::from_str::<Ask>(&sent).unwrap(), ask, "{sent}");
        }
        let answers = [
            Answer::Names { names: vec!["notes.txt".into(), "src/".into()] },
            Answer::Text { text: "one\n".into() },
            Answer::Written,
            Answer::Found { there: true, name: "a.txt".into() },
            Answer::Ran { output: "3 notes.txt\n".into(), ended: Ended::Code(0) },
            Answer::Ran { output: String::new(), ended: Ended::Signal },
            Answer::Ran { output: "begun\n".into(), ended: Ended::Stopped },
            Answer::Refused { why: "../x: `..` leads out of the folder.".into() },
        ];
        for answer in answers {
            let sent = serde_json::to_string(&answer).unwrap();
            assert_eq!(serde_json::from_str::<Answer>(&sent).unwrap(), answer, "{sent}");
        }
        // The shape another dry will read: the kind is a field, in small letters.
        assert_eq!(serde_json::to_value(Ask::Run { command: "ls".into() }).unwrap(), json!({ "ask": "run", "command": "ls" }));
        let ran = Answer::Ran { output: "a\n".into(), ended: Ended::Code(3) };
        assert_eq!(serde_json::to_value(ran).unwrap(), json!({ "answer": "ran", "output": "a\n", "ended": { "code": 3 } }));
        assert_eq!(serde_json::to_value(Ended::Stopped).unwrap(), json!("stopped"));
    }

    #[test]
    fn a_mode_is_written_in_small_letters() {
        assert_eq!(serde_json::to_value(Mode::ALL).unwrap(), json!(["native", "embedded", "connect"]));
        assert_eq!(serde_json::from_str::<Mode>("\"embedded\"").unwrap(), Mode::Embedded);
    }

    #[test]
    fn the_file_tools_say_the_same_words_on_a_machine_as_on_a_folder() {
        let calls: [(&str, Value); 12] = [
            ("read", json!({})),
            ("read", json!({ "path": "src" })),
            ("read", json!({ "path": "notes.txt", "from": 2, "lines": 1 })),
            ("read", json!({ "path": "nope.txt" })),
            ("read", json!({ "path": "../secret" })),
            ("write", json!({ "path": "new/a.txt", "text": "x\ny\n" })),
            ("write", json!({ "path": "src", "text": "x" })),
            ("write", json!({ "path": "/etc/passwd", "text": "x" })),
            ("edit", json!({ "path": "notes.txt", "old": "two", "new": "2" })),
            ("edit", json!({ "path": "notes.txt", "old": "four", "new": "4" })),
            ("read", json!({ "path": "notes.txt" })),
            ("fly", json!({})),
        ];
        let (mut on_folder, mut on_machine) = (folder(), MemoryMachine::holding(folder()));
        let tools = Toolbox::of_files();
        for (name, with) in calls {
            let call = Call { id: "1".into(), name: name.into(), with };
            let from_folder = tools.run(&call, &mut on_folder);
            assert!(matches!(from_folder, Heard::CameBack { .. }));
            assert_eq!(tools.run_on(&call, &mut on_machine), from_folder, "{call:?}");
        }
        assert_eq!(on_machine.folder, on_folder);
        assert_eq!(on_folder.read("notes.txt").unwrap(), "one\n2\nthree\n");
    }

    #[test]
    fn a_machines_folder_finds_and_names_a_path_as_the_folder_inside_does() {
        let (inside, mut machine) = (folder(), MemoryMachine::holding(folder()));
        let through = MachineFolder::new(&mut machine);
        for path in ["notes.txt", "./notes.txt", "src", "src/main.rs", "nope.txt", "", "../secret", "/etc/passwd"] {
            assert_eq!(through.is_there(path), inside.is_there(path), "{path}");
            assert_eq!(through.one_name(path), inside.one_name(path), "{path}");
            assert_eq!(through.names(path), inside.names(path), "{path}");
            assert_eq!(through.read(path), inside.read(path), "{path}");
        }
    }

    #[test]
    fn a_memory_machine_runs_what_it_was_given_and_only_that() {
        let mut machine = machine();
        let ran = machine.answer(Ask::Run { command: "wc -l notes.txt".into() });
        assert_eq!(ran, Answer::Ran { output: "3 notes.txt\n".into(), ended: Ended::Code(0) });
        // One given no function runs no command, and says so.
        let mut files_only = MemoryMachine::holding(folder());
        let refused = files_only.answer(Ask::Run { command: "ls".into() });
        assert_eq!(refused, Answer::Refused { why: "Only files are here: no command can be run.".into() });
    }

    #[test]
    fn a_folder_that_cannot_be_listed_says_why() {
        let mut machine = machine();
        let why = |machine: &mut MemoryMachine, path: &str| match machine.answer(Ask::List { path: path.into() }) {
            Answer::Refused { why } => why,
            other => panic!("{other:?}"),
        };
        assert_eq!(why(&mut machine, "nope"), "nope: no such folder.");
        assert_eq!(why(&mut machine, "notes.txt"), "notes.txt is not a folder.");
        assert_eq!(why(&mut machine, "../x"), "../x: `..` leads out of the folder.");
        assert_eq!(machine.answer(Ask::List { path: String::new() }), Answer::Names { names: vec!["notes.txt".into(), "src/".into()] });
    }

    #[test]
    fn how_a_command_ended_is_one_line() {
        assert_eq!(Ended::Code(0).line(), "[exit 0]");
        assert_eq!(Ended::Code(3).line(), "[exit 3]");
        assert_eq!(Ended::Signal.line(), "[stopped by a signal]");
        assert_eq!(Ended::Stopped.line(), "[stopped by the person]");
        assert!(Ended::Code(0).worked());
        assert!(!Ended::Code(1).worked() && !Ended::Signal.worked() && !Ended::Stopped.worked());
    }
}
