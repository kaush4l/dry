//! stand_in.rs: for tests, an app behind the desk that does an agent's work in a temporary folder of
//! this Mac, as the instance would in its machine. A command may write only there, and reaches no
//! network but this Mac itself (`sandbox-exec`). Pages are fetched with curl and shown as text; the
//! tests that ask the real model see them with Chrome (`stand_in/browser.mjs`).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{Answer, Desk, Request, Target, Wish, Work, desk};

const HOME: &str = "/home/user";
const MOST_SECONDS: u64 = 120;
/// How wide a page is shown when nothing is said.
const WIDE: u32 = 1024;

pub struct StandIn {
    pub desk: Desk,
    /// Every piece of work it was asked for, in order.
    pub asked: Arc<Mutex<Vec<Work>>>,
    home: PathBuf,
    answering: Option<JoinHandle<()>>,
}

impl StandIn {
    /// `name`: a word of the test's own, since tests run side by side.
    pub fn new(name: &str) -> Self {
        Self::start(name, false)
    }

    /// One whose pages are shown by a real browser.
    pub fn with_browser(name: &str) -> Self {
        Self::start(name, true)
    }

    fn start(name: &str, with_browser: bool) -> Self {
        let home = std::env::temp_dir().join(format!("dry-stand-in-{}-{name}", std::process::id()));
        std::fs::create_dir_all(home.join("tmp/bin")).unwrap();
        let home = home.canonicalize().unwrap();
        let python = Command::new("python3").args(["-c", "import sys; print(sys.executable)"]).output().unwrap();
        let link = |program: &std::path::Path, name: &str| std::os::unix::fs::symlink(program, home.join("tmp/bin").join(name)).unwrap();
        link(std::path::Path::new(String::from_utf8_lossy(&python.stdout).trim()), "python3");
        // Called by another program's name, Bun does what that one does. Only the trials need it.
        let bun = std::env::home_dir().unwrap().join(".bun/bin/bun");
        for name in ["bun", "bunx", "node"].iter().filter(|_| bun.exists()) {
            link(&bun, name);
        }
        let (desk, mut wishes) = desk::desk();
        let asked: Arc<Mutex<Vec<Work>>> = Arc::default();
        let (place, heard) = (home.clone(), asked.clone());
        let answering = std::thread::spawn(move || {
            let browser = with_browser.then(|| Browser::new(&place.join("tmp/chrome")));
            let mut machine = Machine { home: place, started: BTreeMap::new(), groups: Vec::new(), browser };
            while let Ok(Request { wish, answer }) = pollster::block_on(wishes.recv()) {
                let Wish::Instance(work) = wish else {
                    answer.give(Err("only an instance stands in here".to_string()));
                    continue;
                };
                heard.lock().unwrap().push(work.clone());
                let came = machine.done(&work, &answer);
                answer.give(came.map(engine::Said::from));
            }
        });
        StandIn { desk, asked, home, answering: Some(answering) }
    }

    /// Where the folder `/home/user/{name}` is on this Mac.
    pub fn folder(&self, name: &str) -> PathBuf {
        self.home.join(name)
    }

    /// Lets the desk go, so that its thread ends, and removes the folder. Every toolbox made with
    /// the desk is to be gone by then.
    pub fn end(mut self) {
        self.desk = Desk::closed();
        self.answering.take().map(JoinHandle::join);
        std::fs::remove_dir_all(&self.home).unwrap();
    }
}

struct Machine {
    home: PathBuf,
    started: BTreeMap<String, Started>,
    /// The process group of every command, so that nothing it left behind goes on after the test.
    groups: Vec<u32>,
    browser: Option<Browser>,
}

/// A command that goes on by itself.
struct Started {
    child: Child,
    command: String,
    folder: String,
    began: Instant,
    is_suspended: bool,
}

impl Drop for Machine {
    fn drop(&mut self) {
        for group in &self.groups {
            signal("KILL", *group);
        }
        for started in self.started.values_mut() {
            let _ = started.child.wait(); // it was just ended: this only lets the system forget it
        }
    }
}

/// To a command and all that it started. One that has ended is there no more, which is fine.
fn signal(name: &str, group: u32) {
    let _ = Command::new("kill").args([format!("-{name}"), "--".into(), format!("-{group}")]).stderr(Stdio::null()).status();
}

impl Machine {
    fn done(&mut self, work: &Work, answer: &Answer) -> Result<String, String> {
        let problem = |problem: std::io::Error| problem.to_string();
        match work {
            Work::Look { folder, expanded, open } => {
                let folder = self.made(folder)?;
                let mut tree = Vec::new();
                listed(&folder, "", expanded, &mut tree);
                let files: Vec<Value> = open.iter().map(|path| read(&folder, path)).collect();
                Ok(json!({ "words": "", "failed": false, "tree": tree, "files": files }).to_string())
            }
            Work::Write { folder, path, text } => {
                let full = self.made(folder)?.join(path);
                full.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&full, text)).map_err(|problem| format!("instance 1: {path}: not written: {problem}"))?;
                Ok(format!("instance 1: wrote {path}, {} bytes", text.len()))
            }
            Work::Edit { folder, path, old, new } => {
                let full = self.made(folder)?.join(path);
                let text = std::fs::read_to_string(&full).map_err(|problem| format!("instance 1: {path}: {problem}"))?;
                match text.matches(old).count() {
                    1 => std::fs::write(&full, text.replacen(old, new, 1)).map(|()| format!("instance 1: changed {path}")).map_err(problem),
                    0 => Err(format!("instance 1: {path}: the old text is not in it, to the letter")),
                    times => Err(format!("instance 1: {path}: the old text is in it {times} times: give more of the lines around it")),
                }
            }
            Work::Run { folder, command, .. } => self.ran(folder, command, answer),
            Work::Start { folder, name, command } => self.start(folder, name, command),
            Work::Runs => {
                let names: Vec<String> = self.started.keys().cloned().collect();
                let runs: Vec<Value> = names.iter().map(|name| self.told(name)).collect();
                Ok(json!({ "words": "", "failed": false, "runs": runs }).to_string())
            }
            Work::Output { name } => self.known(name).map(drop).map(|()| self.written(name)),
            Work::Suspend { name } => self.signalled(name, "STOP", "suspended"),
            Work::Resume { name } => self.signalled(name, "CONT", "goes on"),
            Work::Stop { name } => {
                let said = self.signalled(name, "KILL", "stopped")?;
                self.known(name)?.child.wait().map_err(problem)?;
                Ok(said)
            }
            Work::Preview { port, path, width } => {
                let port = port.or_else(|| self.first_port()).ok_or("instance 1: nothing answers on a port: start a server with terminal.start first")?;
                let url = format!("http://127.0.0.1:{port}{}", path.as_deref().unwrap_or("/"));
                match &mut self.browser {
                    Some(browser) => browser.asked(json!({ "url": url, "width": width.unwrap_or(WIDE) })),
                    None => fetched(&url),
                }
            }
            Work::Press { on } => self.on_page(json!({ "press": target(on) })),
            Work::Fill { on, text } => self.on_page(json!({ "fill": target(on), "text": text })),
        }
    }

    /// The agent's folder on this Mac, made when it is not there.
    fn made(&self, folder: &str) -> Result<PathBuf, String> {
        let folder = self.home.join(folder.strip_prefix(HOME).unwrap().trim_matches('/'));
        std::fs::create_dir_all(&folder).map_err(|problem| problem.to_string())?;
        Ok(folder)
    }

    /// Starts a shell command as the machine runs it, in a process group of its own.
    fn spawned(&mut self, folder: &str, command: &str, written_to: &Path) -> Result<Child, String> {
        let folder = self.made(folder)?;
        let here = self.home.to_str().unwrap();
        let only_here = format!(
            "(version 1)(allow default)(deny network*)(allow network* (local ip \"localhost:*\"))(allow network* (remote ip \"localhost:*\"))(deny file-write*)(allow file-write* (subpath \"{here}\") (subpath \"/dev\"))"
        );
        let out = std::fs::File::create(written_to).map_err(|problem| problem.to_string())?;
        let script = format!("{{ {}\n}} 2>&1", command.replace("/tmp", &format!("{here}/tmp")).replace(HOME, here));
        let child = Command::new("sandbox-exec")
            .args(["-p", &only_here, "sh", "-c", &script])
            .current_dir(folder)
            .env("HOME", &self.home)
            // What the machine has, and not all that this Mac has.
            .env("PATH", format!("{here}/tmp/bin:/usr/bin:/bin:/usr/sbin:/sbin"))
            .env("TMPDIR", self.home.join("tmp"))
            .env("PYTHONUNBUFFERED", "1")
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|problem| problem.to_string())?;
        self.groups.push(child.id());
        Ok(child)
    }

    /// What a command wrote, with the machine's names for its folders.
    fn read_back(&self, written: &Path) -> String {
        let here = self.home.to_str().unwrap();
        let words = std::fs::read(written).unwrap_or_default();
        String::from_utf8_lossy(&words).replace(&format!("{here}/tmp"), "/tmp").replace(here, HOME)
    }

    /// A command as the machine runs it: in the folder, what it wrote and its exit code. Ended when
    /// nobody waits for its answer any more.
    fn ran(&mut self, folder: &str, command: &str, answer: &Answer) -> Result<String, String> {
        let written = self.home.join("tmp/written");
        let mut child = self.spawned(folder, command, &written)?;
        let began = Instant::now();
        let code = loop {
            if let Some(status) = child.try_wait().map_err(|problem| problem.to_string())? {
                break status.code();
            }
            if answer.is_let_go() || began.elapsed() > Duration::from_secs(MOST_SECONDS) {
                signal("KILL", child.id());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let words = self.read_back(&written);
        match code {
            Some(0) => Ok(format!("instance 1: {words}[exit 0]")),
            Some(code) => Err(format!("instance 1: {words}[exit {code}]")),
            None => Err(format!("instance 1: {words}[stopped: it was given {MOST_SECONDS} s]")),
        }
    }

    fn log(&self, name: &str) -> PathBuf {
        self.home.join(format!("tmp/run-{name}"))
    }

    fn start(&mut self, folder: &str, name: &str, command: &str) -> Result<String, String> {
        let is_name = !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_');
        if !is_name {
            return Err(format!("instance 1: {name:?} is not a name: letters, digits, - and _"));
        }
        if self.started.get_mut(name).is_some_and(|before| before.child.try_wait().is_ok_and(|ended| ended.is_none())) {
            return Err(format!("instance 1: {name} runs already: stop it first"));
        }
        let child = self.spawned(folder, command, &self.log(name))?;
        self.started.insert(name.into(), Started { child, command: command.into(), folder: folder.into(), began: Instant::now(), is_suspended: false });
        std::thread::sleep(Duration::from_millis(700));
        match self.told(name)["code"].as_i64() {
            Some(code) => Err(format!("instance 1: {name} ended at once with exit code {code}:\n{}", self.written(name))),
            None => Ok(format!("instance 1: {name} runs")),
        }
    }

    fn known(&mut self, name: &str) -> Result<&mut Started, String> {
        let names = self.started.keys().cloned().collect::<Vec<_>>().join(", ");
        self.started.get_mut(name).ok_or(format!("instance 1: nothing was started as {name} (there is: {names})"))
    }

    fn written(&self, name: &str) -> String {
        let words = self.read_back(&self.log(name));
        let lines: Vec<&str> = words.lines().collect();
        lines[lines.len().saturating_sub(100)..].join("\n")
    }

    fn signalled(&mut self, name: &str, with: &str, said: &str) -> Result<String, String> {
        let started = self.known(name)?;
        started.is_suspended = with == "STOP";
        signal(with, started.child.id());
        Ok(format!("instance 1: {name} {said}"))
    }

    /// One started command as the machine tells of it.
    fn told(&mut self, name: &str) -> Value {
        let words = self.written(name);
        let lines: Vec<&str> = words.lines().collect();
        let started = self.started.get_mut(name).unwrap();
        // One ended by a signal has no code of its own: a shell says 128 and the signal's number.
        let code = started.child.try_wait().unwrap().map(|ended| ended.code().unwrap_or(137));
        let state = match code {
            Some(_) => "ended",
            None if started.is_suspended => "suspended",
            None => "running",
        };
        let ports = if code.is_none() { ports(started.child.id()) } else { Vec::new() };
        json!({ "name": name, "command": started.command, "folder": started.folder, "state": state, "code": code, "ports": ports, "seconds": started.began.elapsed().as_secs(), "last": lines[lines.len().saturating_sub(5)..] })
    }

    fn first_port(&self) -> Option<u16> {
        self.started.values().flat_map(|started| ports(started.child.id())).next()
    }

    fn on_page(&mut self, asked: Value) -> Result<String, String> {
        self.browser.as_mut().ok_or("instance 1: this preview gives a page's text only: nothing can be pressed or filled in")?.asked(asked)
    }
}

fn target(on: &Target) -> Value {
    match on {
        Target::Selector(selector) => json!({ "selector": selector }),
        Target::Words(words) => json!({ "words": words }),
    }
}

/// The ports a process group answers on.
fn ports(group: u32) -> Vec<u16> {
    let listed = Command::new("lsof").args(["-a", "-nP", "-iTCP", "-sTCP:LISTEN", "-g", &group.to_string(), "-Fn"]).output().unwrap();
    let mut ports: Vec<u16> = String::from_utf8_lossy(&listed.stdout).lines().filter_map(|line| line.strip_prefix('n')?.rsplit_once(':')?.1.parse().ok()).collect();
    ports.dedup();
    ports
}

fn fetched(url: &str) -> Result<String, String> {
    let got = Command::new("curl").args(["-sS", "-w", "\nstatus %{http_code}", url]).output().unwrap();
    if !got.status.success() {
        return Err(format!("instance 1: {url} does not answer: {}", String::from_utf8_lossy(&got.stderr).trim()));
    }
    Ok(json!({ "words": format!("{url}\n{}\n(no picture here)", String::from_utf8_lossy(&got.stdout)), "failed": false, "picture": null }).to_string())
}

/// Chrome, asked line by line.
struct Browser {
    node: Child,
    /// Closed, it ends node, which ends its Chrome.
    asks: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
}

impl Browser {
    fn new(folder: &Path) -> Self {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/src/stand_in/browser.mjs");
        let mut node = Command::new("node").arg(script).arg(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (asks, answers) = (node.stdin.take(), BufReader::new(node.stdout.take().unwrap()));
        Browser { node, asks, answers }
    }

    fn asked(&mut self, asked: Value) -> Result<String, String> {
        let mut answer = String::new();
        writeln!(self.asks.as_ref().unwrap(), "{asked}").and_then(|()| self.answers.read_line(&mut answer)).map_err(|problem| problem.to_string())?;
        let answer: Value = serde_json::from_str(&answer).map_err(|problem| problem.to_string())?;
        let words = answer["words"].as_str().unwrap_or_default();
        if answer["failed"] == true { Err(format!("instance 1: {words}")) } else { Ok(answer.to_string()) }
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.asks = None;
        let _ = self.node.wait(); // it ends by itself: this only waits until it has
    }
}

/// The folder's entries, each followed by its own when it is one of `expanded`.
fn listed(folder: &Path, above: &str, expanded: &[String], tree: &mut Vec<Value>) {
    let mut names: Vec<String> = std::fs::read_dir(folder.join(above)).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
    names.sort();
    for name in names {
        let path = if above.is_empty() { name } else { format!("{above}/{name}") };
        let about = std::fs::metadata(folder.join(&path)).unwrap();
        tree.push(json!({ "path": path, "dir": about.is_dir(), "size": about.len() }));
        if about.is_dir() && expanded.contains(&path) {
            listed(folder, &path, expanded, tree);
        }
    }
}

fn read(folder: &Path, path: &str) -> Value {
    match std::fs::read_to_string(folder.join(path)) {
        // As much of it as the machine gives (`unkernel/tools.js`).
        Ok(text) => json!({ "path": path, "text": text.chars().take(40_000).collect::<String>(), "cut": text.chars().count() > 40_000 }),
        Err(_) => json!({ "path": path, "problem": "it is not there any more" }),
    }
}
