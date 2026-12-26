//! computer: what an agent does on this computer, in a folder of its own. It takes and answers the same
//! JSON as `act` in `unkernel/tools.js`, which does the same in a Linux machine: one kind of work, two
//! places.
//!
//! | file | what |
//! |---|---|
//! | `files.rs` | the folder and its files; nothing outside it, whatever a path or a link says, and nothing that git would run |
//! | `shell.rs` | a command as the person's terminal runs it, without the app's own variables |
//! | `programs.rs` | what runs, what goes on, and the end of both |
//! | `hold.rs` | a command that nobody is asked about, held to its folder by the system |
//! | `page.rs` | what a server started here answers, as text |
//!
//! A file is held to the folder. A command is not, unless `held` says so: it can do whatever the person can. So the
//! app asks the person before one, and nothing here does: whoever calls `act` has the person's yes.

mod files;
mod hold;
mod left;
mod page;
mod programs;
mod shell;

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use base64::Engine;
use serde::Deserialize;
use serde_json::{Value, json};

use files::Files;
pub use hold::{Held, why_it_cannot_hold};
use programs::Programs;
pub use shell::Shell;

use crate::Stop;

/// (As in `unkernel/tools.js`.)
const MOST_ENTRIES: usize = 300;
const MOST_LETTERS: usize = 40_000;
const MOST_EDITED: usize = 1024 * 1024;
const NEVER_EXPANDED: [&str; 3] = [".git", "__pycache__", "node_modules"];
/// How long a command may run when nothing is said, and at the most.
const SECONDS: u64 = 120;
const MOST_SECONDS: u64 = 600;

/// Where the agents' folders are.
#[derive(Debug, Clone, PartialEq)]
pub struct Home {
    /// A whole path. A folder of an agent is in it.
    pub folder: PathBuf,
    /// Where the app keeps its own files: no agent works there.
    pub closed: Vec<PathBuf>,
}

/// This computer, as the agents reach it. One for the whole app.
#[derive(Default)]
pub struct Computer {
    programs: Arc<Programs>,
    shell: OnceLock<Shell>,
}

/// One piece of work. What each kind needs of these, it says when it is not there.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Given {
    folder: String,
    path: Option<String>,
    text: String,
    old: String,
    new: String,
    command: String,
    name: String,
    expanded: Vec<String>,
    open: Vec<String>,
    seconds: Option<u64>,
    /// A command with this is held to its folder.
    held: Option<Held>,
    port: Option<u16>,
    at: u64,
    most: usize,
}

impl Computer {
    /// Does one piece of work and waits for it: on a thread of its own. `stop`: the person's, or that
    /// nobody waits for the answer any more.
    pub fn act(&self, home: &Home, what: &str, given: &str, stop: &Stop) -> String {
        let read = serde_json::from_str::<Given>(given).map_err(|problem| format!("the work could not be read: {problem}"));
        let answer = match read.and_then(|given| self.does(home, what, &given, stop)) {
            Ok(Value::String(words)) => json!({ "words": words, "failed": false }),
            Ok(answer) => answer,
            Err(words) => json!({ "words": words, "failed": true }),
        };
        answer.to_string()
    }

    fn does(&self, home: &Home, what: &str, given: &Given, stop: &Stop) -> Result<Value, String> {
        let files = || Files::open(&home.folder, &given.folder, &home.closed);
        let (folder, name) = (given.folder.as_str(), given.name.as_str());
        match what {
            "look" => Ok(looked(&files()?, given)),
            "read" => read(&files()?, given),
            "write" => written(&files()?, given).map(Value::from),
            "edit" => edited(&files()?, given).map(Value::from),
            "piece" => piece(&files()?, given).map(Value::from),
            "run" => files().and_then(|_| self.run(given, stop)).map(Value::from),
            "start" => files().and_then(|_| self.start(given, stop)).map(Value::from),
            "runs" => self.runs(folder),
            "output" => self.programs.output(folder, name).map(Value::from),
            "suspend" => self.programs.suspend(folder, name).map(Value::from),
            "resume" => self.programs.resume(folder, name).map(Value::from),
            "stop" => self.programs.stop(folder, name).map(Value::from),
            "preview" => self.seen(given),
            "press" | "fill" => Err(page::CANNOT_PRESS.to_string()),
            // A command is ended by its own `stop`.
            "halt" => Ok(Value::from("")),
            other => Err(format!("{other}: not something that is done on this computer")),
        }
    }

    /// The person's shell, asked once where their programs are: that may take a second.
    pub fn shell(&self) -> &Shell {
        self.shell.get_or_init(Shell::found)
    }

    /// The app ends: nothing an agent started goes on without it.
    pub fn note_in(&self, file: &std::path::Path) -> usize {
        self.programs.note_in(file)
    }

    pub fn end_all(&self) {
        self.programs.end_all();
    }

    fn run(&self, given: &Given, stop: &Stop) -> Result<String, String> {
        let command = named(&given.command, "give the command to run")?;
        let most = given.seconds.unwrap_or(SECONDS).clamp(1, MOST_SECONDS);
        self.programs.run(&self.shell().held(given.held.as_ref()), &given.folder, command, Duration::from_secs(most), stop)
    }

    fn start(&self, given: &Given, stop: &Stop) -> Result<String, String> {
        let command = named(&given.command, "give the command to start")?;
        self.programs.start(&self.shell().held(given.held.as_ref()), &given.folder, &given.name, command, stop)
    }

    fn runs(&self, folder: &str) -> Result<Value, String> {
        let (runs, listening) = self.programs.listed(folder);
        Ok(json!({ "words": "", "failed": false, "runs": runs, "listening": listening, "port": self.programs.port_of(folder)? }))
    }

    /// Only what was started in this folder is asked: another program on this computer may act on a
    /// visit, and nobody agreed to one.
    fn seen(&self, given: &Given) -> Result<Value, String> {
        let ports = self.programs.ports_in(&given.folder);
        let port = match given.port {
            Some(port) if ports.contains(&port) => port,
            Some(port) => return Err(format!("nothing you started listens on port {port}: another folder's page was not made here")),
            None => *ports.first().ok_or("nothing you started listens on a port: start a server with terminal.start first")?,
        };
        let words = page::fetched(port, given.path.as_deref().unwrap_or("/"))?;
        Ok(json!({ "words": words, "failed": false, "picture": null, "port": port }))
    }
}

impl Given {
    fn path(&self) -> Result<&str, String> {
        named(self.path.as_deref().unwrap_or_default(), "give the path of the file")
    }
}

fn named<'a>(given: &'a str, missing: &str) -> Result<&'a str, String> {
    if given.trim().is_empty() { Err(missing.to_string()) } else { Ok(given) }
}

/// The entries of the folder, then those of each folder unfolded, as they were asked for; and the text
/// of the open files.
fn looked(files: &Files, given: &Given) -> Value {
    let is_listed = |path: &&String| !path.is_empty() && !path.split('/').any(|name| NEVER_EXPANDED.contains(&name));
    let folders = std::iter::once("").chain(given.expanded.iter().filter(is_listed).map(String::as_str));
    let mut tree: Vec<Value> = Vec::new();
    for folder in folders {
        let above = if folder.is_empty() { String::new() } else { format!("{}/", folder.trim_matches('/')) };
        // (One that is gone since has no entries.)
        for entry in files.entries(folder).unwrap_or_default() {
            tree.push(json!({ "path": format!("{above}{}", entry.name), "dir": entry.is_folder, "size": entry.size }));
        }
    }
    tree.truncate(MOST_ENTRIES);
    let open: Vec<Value> = given.open.iter().map(|path| shown(files, path)).collect();
    json!({ "words": "", "failed": false, "tree": tree, "files": open })
}

/// An open file: as much of its text as a prompt has room for, or why there is none.
fn shown(files: &Files, path: &str) -> Value {
    let read = files.read(path, MOST_LETTERS * 4);
    let text = read.map_err(|why| why.to_string()).and_then(|(bytes, has_more)| text_of(bytes, has_more).ok_or("it is not a text file".to_string()));
    match text {
        Err(problem) => json!({ "path": path, "problem": problem }),
        Ok(text) => json!({ "path": path, "text": text.chars().take(MOST_LETTERS).collect::<String>(), "cut": text.chars().count() > MOST_LETTERS }),
    }
}

/// These bytes as text; none when they are not. `is_cut`: they may end inside a letter.
fn text_of(bytes: Vec<u8>, is_cut: bool) -> Option<String> {
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(problem) if is_cut && problem.utf8_error().error_len().is_none() => {
            let whole = problem.utf8_error().valid_up_to();
            String::from_utf8(problem.into_bytes()[..whole].to_vec()).ok()?
        }
        Err(_) => return None,
    };
    if text.contains('\0') { None } else { Some(text) }
}

/// All of a file's text, or none of it: saved again, a part would lose the rest.
fn whole(files: &Files, path: &str) -> Result<String, String> {
    let (bytes, has_more) = files.read(path, MOST_EDITED).map_err(|why| why.to_string())?;
    if has_more {
        return Err(format!("larger than {} MB, so it is not opened here", MOST_EDITED / 1024 / 1024));
    }
    text_of(bytes, false).ok_or_else(|| "not a text file".to_string())
}

fn read(files: &Files, given: &Given) -> Result<Value, String> {
    let path = given.path()?;
    let text = whole(files, path).map_err(|why| format!("{path}: not read: {why}"))?;
    Ok(json!({ "words": "", "failed": false, "text": text }))
}

fn written(files: &Files, given: &Given) -> Result<String, String> {
    let path = given.path()?;
    files.write(path, &given.text).map_err(|why| format!("{path}: not written: {why}"))?;
    Ok(format!("wrote {path}, {} bytes", given.text.len()))
}

fn edited(files: &Files, given: &Given) -> Result<String, String> {
    let path = given.path()?;
    let not = |why: String| format!("{path}: not edited: {why}");
    if given.old.is_empty() {
        return Err(not("give the text to replace, as it is in the file".into()));
    }
    let text = whole(files, path).map_err(not)?;
    match text.matches(&given.old).count() {
        0 => return Err(not("the text to replace is not in it. Read the file again and copy the text exactly, with its spaces.".into())),
        1 => {}
        times => return Err(not(format!("the text to replace is in it {times} times. Give more of the lines around the one you mean."))),
    }
    files.write(path, &text.replacen(&given.old, &given.new, 1)).map_err(|why| not(why.to_string()))?;
    Ok(format!("edited {path}"))
}

fn piece(files: &Files, given: &Given) -> Result<String, String> {
    let path = given.path()?;
    let bytes = files.piece(path, given.at, given.most.min(MOST_EDITED)).map_err(|why| format!("{path}: not read: {why}"))?;
    Ok(format!("{}\n", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    /// A home folder, and one piece of work done in `dev/ada` of it.
    struct Ada {
        _scratch: Scratch,
        computer: Computer,
        home: Home,
        folder: String,
    }

    impl Ada {
        fn new(test: &str) -> Ada {
            let scratch = Scratch::new(test);
            let home = Home { folder: scratch.path.join("dry"), closed: vec![scratch.path.join("dry/state")] };
            let folder = home.folder.join("dev/ada").to_str().unwrap().to_string();
            let computer = Computer::default();
            computer.shell.set(Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin:/usr/sbin:/sbin".into(), held: None }).unwrap();
            Ada { _scratch: scratch, computer, home, folder }
        }

        fn does(&self, what: &str, mut given: Value) -> Result<Value, String> {
            given["folder"] = given.get("folder").cloned().unwrap_or(json!(self.folder));
            let came: Value = serde_json::from_str(&self.computer.act(&self.home, what, &given.to_string(), &Stop::new())).unwrap();
            if came["failed"] == true { Err(came["words"].as_str().unwrap().to_string()) } else { Ok(came) }
        }
    }

    #[test]
    fn work_is_answered_as_the_linux_machine_answers_it() {
        let ada = Ada::new("acts");
        let words = |came: Result<Value, String>| came.map(|came| came["words"].as_str().unwrap().to_string());
        assert_eq!(words(ada.does("write", json!({ "path": "src/a.py", "text": "print('é')\n" }))).unwrap(), "wrote src/a.py, 12 bytes");
        assert_eq!(words(ada.does("edit", json!({ "path": "src/a.py", "old": "é", "new": "e" }))).unwrap(), "edited src/a.py");
        assert!(ada.does("edit", json!({ "path": "src/a.py", "old": "é", "new": "e" })).unwrap_err().contains("not in it"));
        assert!(ada.does("edit", json!({ "path": "src/a.py", "old": "'", "new": "" })).unwrap_err().contains("in it 2 times"));
        assert_eq!(words(ada.does("run", json!({ "command": "python3 src/a.py" }))).unwrap(), "e\n[exit 0]");
        assert_eq!(ada.does("read", json!({ "path": "src/a.py" })).unwrap()["text"], "print('e')\n");
        std::fs::write(format!("{}/data", ada.folder), [0, 159]).unwrap();
        let look = ada.does("look", json!({ "expanded": ["src", "gone"], "open": ["src/a.py", "no", "src", "data", "../b"] })).unwrap();
        assert_eq!(look["tree"], json!([{ "path": "src", "dir": true, "size": 0 }, { "path": "data", "dir": false, "size": 2 }, { "path": "src/a.py", "dir": false, "size": 11 }]));
        assert_eq!(look["files"][0], json!({ "path": "src/a.py", "text": "print('e')\n", "cut": false }));
        let problems: Vec<&str> = look["files"].as_array().unwrap()[1..].iter().map(|file| file["problem"].as_str().unwrap()).collect();
        assert_eq!(problems, ["it is not there any more", "it is a folder, not a file", "it is not a text file", "../b is not a path in the folder"]);
        assert_eq!(words(ada.does("piece", json!({ "path": "data", "at": 0, "most": 10 }))).unwrap(), "AJ8=\n");
    }

    #[test]
    fn no_work_is_done_in_a_folder_outside_the_home_folder_or_where_the_app_keeps_its_own() {
        let ada = Ada::new("acts-outside");
        let state = ada.home.folder.join("state/agents");
        for folder in ["/tmp", "/", "", "dev/ada", ada.home.folder.to_str().unwrap(), &format!("{}/../../..", ada.folder), state.to_str().unwrap()] {
            for (what, given) in [("look", json!({})), ("write", json!({ "path": "a", "text": "a" })), ("run", json!({ "command": "touch ran" })), ("start", json!({ "name": "web", "command": "touch ran" }))] {
                let mut given = given;
                given["folder"] = json!(folder);
                assert!(ada.does(what, given).is_err(), "{what} in {folder:?}");
            }
        }
        assert!(!ada.home.folder.join("ran").exists());
    }

    #[test]
    fn a_page_is_asked_only_of_what_the_agent_started_and_nothing_on_it_is_pressed() {
        let ada = Ada::new("acts-page");
        assert!(ada.does("preview", json!({ "path": "/" })).unwrap_err().contains("start a server with terminal.start first"));
        let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(ada.does("preview", json!({ "port": other.local_addr().unwrap().port() })).unwrap_err().contains("nothing you started listens on port"));
        ada.does("write", json!({ "path": "index.html", "text": "<h1>Boats</h1>" })).unwrap();
        ada.does("start", json!({ "name": "web", "command": "python3 -m http.server 0 --bind 127.0.0.1" })).unwrap();
        let seen = ada.does("preview", json!({ "path": null })).unwrap();
        assert!(seen["words"].as_str().unwrap().contains("\nBoats\n") && seen["words"].as_str().unwrap().contains("No browser drew this page"), "{seen}");
        assert!(ada.does("press", json!({ "text": "Add" })).unwrap_err().contains("no browser draws the page"));
        ada.does("stop", json!({ "name": "web" })).unwrap();
        ada.computer.end_all();
    }

    #[test]
    fn two_folders_each_serve_a_page_and_each_sees_its_own() {
        let ada = Ada::new("acts-two");
        let bob = ada.home.folder.join("dev/bob").to_str().unwrap().to_string();
        for (folder, heading) in [(&ada.folder, "Boats"), (&bob, "Cars")] {
            ada.does("write", json!({ "folder": folder, "path": "index.html", "text": format!("<h1>{heading}</h1>") })).unwrap();
            ada.does("start", json!({ "folder": folder, "name": "web", "command": "python3 -m http.server $PORT --bind 127.0.0.1" })).unwrap();
        }
        let see = |folder: &str, port: Value| ada.does("preview", json!({ "folder": folder, "port": port })).map(|seen| seen["words"].as_str().unwrap().to_string());
        assert!(see(&ada.folder, Value::Null).unwrap().contains("Boats") && see(&bob, Value::Null).unwrap().contains("Cars"));
        let runs = ada.does("runs", json!({ "folder": bob })).unwrap();
        assert_eq!((runs["runs"].as_array().unwrap().len(), &runs["listening"][0]), (1, &runs["port"]));
        assert!(see(&ada.folder, runs["port"].clone()).unwrap_err().contains("another folder's"));
        ada.does("stop", json!({ "folder": bob, "name": "web" })).unwrap();
        assert!(see(&ada.folder, Value::Null).unwrap().contains("Boats"));
        ada.computer.end_all();
    }

    #[test]
    fn work_nobody_knows_or_that_cannot_be_read_is_an_error_and_no_panic() {
        let ada = Ada::new("acts-odd");
        assert!(ada.does("fly", json!({})).unwrap_err().contains("fly"));
        assert!(ada.computer.act(&ada.home, "run", "not json", &Stop::new()).contains("could not be read"));
        assert!(ada.does("run", json!({ "command": "  " })).unwrap_err().contains("give the command"));
    }
}
