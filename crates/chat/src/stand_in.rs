//! stand_in.rs: for tests, an app behind the desk that does an agent's work in a temporary folder of
//! this computer, as the instance would in its machine. A command may write only there, and on a Mac
//! it reaches no network but the Mac itself (`fenced`). Pages are fetched with curl and shown as text; the
//! tests that ask the real model see them with Chrome (`stand_in/browser.mjs`).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::{Answer, Desk, Request, Target, Wish, Work, desk};

const HOME: &str = "/home/user";
const MOST_SECONDS: u64 = 600;
/// As in `unkernel/tools.js`.
const MOST_BACK: usize = 16 * 1024;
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
        Self::beside(name, false, nothing_else)
    }

    /// One whose pages are shown by a real browser.
    pub fn with_browser(name: &str) -> Self {
        Self::beside(name, true, nothing_else)
    }

    /// One beside an app that does what is asked of the app itself.
    pub fn beside(name: &str, with_browser: bool, mut does: impl FnMut(&Wish) -> Result<String, String> + Send + 'static) -> Self {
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
            let mut machine = Machine { home: place, started: BTreeMap::new(), given: BTreeMap::new(), groups: Vec::new(), browser };
            while let Ok(Request { wish, answer, .. }) = pollster::block_on(wishes.recv()) {
                let Wish::Work(crate::Machine::Sandbox, work) = &wish else {
                    answer.give(does(&wish).map(engine::Said::from));
                    continue;
                };
                heard.lock().unwrap().push(work.clone());
                let came = machine.done(work, &answer);
                answer.give(came.map(engine::Said::from));
            }
        });
        StandIn { desk, asked, home, answering: Some(answering) }
    }

    /// Where the folder `/home/user/{name}` is on this computer.
    pub fn folder(&self, name: &str) -> PathBuf {
        self.home.join(name)
    }

    /// Lets the desk go, so that its thread ends, and removes the folder. Every toolbox made with
    /// the desk is to be gone by then.
    pub fn end(mut self) {
        self.desk = Desk::closed();
        self.answering.take().map(JoinHandle::join);
        // (A Chrome that was just closed may still write in its folder for a moment.)
        let is_gone = (0..50).any(|_| std::fs::remove_dir_all(&self.home).is_ok() || { std::thread::sleep(Duration::from_millis(100)); !self.home.exists() });
        assert!(is_gone, "{} is not removed", self.home.display());
    }
}

fn nothing_else(_: &Wish) -> Result<String, String> {
    Err("only an instance stands in here".to_string())
}

struct Machine {
    home: PathBuf,
    /// By the folder and the name there.
    started: BTreeMap<Key, Started>,
    /// The port that is a folder's own.
    given: BTreeMap<String, u16>,
    /// The process groups that still go on, so that nothing a command left behind goes on after the test. One that
    /// is over is not kept: its number may be another test's command by then.
    groups: Vec<u32>,
    browser: Option<Browser>,
}

type Key = (String, String);

/// A command that goes on by itself.
struct Started {
    child: Child,
    command: String,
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

/// As much of what a command wrote as a machine says at once: the end of it.
fn end_of(words: String) -> String {
    let over = words.chars().count().saturating_sub(MOST_BACK);
    if over == 0 { words } else { format!("[the first {over} letters are left out]\n{}", words.chars().skip(over).collect::<String>()) }
}

/// A shell command that may write only under `here`, and reaches no network but this Mac itself.
#[cfg(target_os = "macos")]
fn fenced(here: &str, script: &str) -> Command {
    let only_here = format!(
        "(version 1)(allow default)(deny network*)(allow network-bind (local ip \"localhost:*\"))(allow network-inbound (local ip \"localhost:*\"))(allow network-outbound (remote ip \"localhost:*\"))(deny file-write*)(allow file-write* (subpath \"{here}\") (subpath \"/dev\"))"
    );
    let mut fenced = Command::new("sandbox-exec");
    fenced.args(["-p", &only_here, "sh", "-c", script]);
    fenced
}

/// A shell command that may write only under `here`: in a view of the disk of its own, all else is to be
/// read only. The network is left as it is, since the tests ask the pages it serves from outside of it.
/// Where `CI` is set it is a plain one: such a machine is thrown away after its tests, and a new Ubuntu
/// lets no person make a view of their own.
#[cfg(not(target_os = "macos"))]
fn fenced(here: &str, script: &str) -> Command {
    if std::env::var_os("CI").is_some() {
        let mut plain = Command::new("sh");
        plain.args(["-c", script]);
        return plain;
    }
    let only_here = r#"mount --bind "$1" "$1" && mount -o remount,bind,ro=recursive / && mount -o remount,bind,rw "$1" && cd "$PWD" && exec sh -c "$2""#;
    let mut fenced = Command::new("unshare");
    fenced.args(["--map-root-user", "--mount", "sh", "-c", only_here, "sh", here, script]);
    fenced
}

/// To a command and all that it started: whether any of it is still there. (`0` asks only that.)
fn signal(name: &str, group: u32) -> bool {
    Command::new("kill").args([format!("-{name}"), "--".into(), format!("-{group}")]).stderr(Stdio::null()).status().is_ok_and(|came| came.success())
}

/// Ends a command, whose shell is gone, with all it started. Once is not enough: what the shell began just as it was
/// killed is missed, and would still write in a folder that another command has by then.
fn end_all(group: u32) {
    while signal("KILL", group) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

impl Machine {
    fn done(&mut self, work: &Work, answer: &Answer) -> Result<String, String> {
        let problem = |problem: std::io::Error| problem.to_string();
        match work {
            Work::Look { folder, expanded, open, .. } => {
                let folder = self.made(folder)?;
                let mut tree = Vec::new();
                listed(&folder, "", expanded, &mut tree);
                let files: Vec<Value> = open.iter().map(|path| read(&folder, path)).collect();
                Ok(json!({ "words": "", "failed": false, "tree": tree, "files": files }).to_string())
            }
            Work::Wake { folder } => self.made(folder).map(|_| "instance 1".to_string()),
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
            Work::Start { folder, name, command, .. } => self.start(folder, name, command),
            Work::Copy { folder, .. } | Work::TakeIn { folder, .. } | Work::Compare { folder, .. } | Work::Room { folder } | Work::Remove { folder, .. } => self.ran(folder, &crate::desk::with_copies(work).unwrap()?, answer),
            Work::Piece { folder, path, at, most } => self.ran(folder, &crate::desk::piece(path, *at, *most), answer),
            Work::Runs { folder } => {
                let port = self.port_of(folder);
                let keys: Vec<Key> = self.started.keys().filter(|(of, _)| of == folder).cloned().collect();
                let runs: Vec<Value> = keys.iter().map(|key| self.told(key)).collect();
                Ok(json!({ "words": "", "failed": false, "runs": runs, "port": port }).to_string())
            }
            Work::Output { folder, name } => self.known(folder, name).map(drop).map(|()| self.written(&key(folder, name))),
            Work::Suspend { folder, name } => self.signalled(folder, name, "STOP", "suspended"),
            Work::Resume { folder, name } => self.signalled(folder, name, "CONT", "goes on"),
            Work::Stop { folder, name } => {
                let said = self.signalled(folder, name, "KILL", "stopped")?;
                let child = &mut self.known(folder, name)?.child;
                child.wait().map_err(problem)?;
                end_all(child.id());
                Ok(said)
            }
            Work::Preview { folder, port, path, width } => {
                let own = self.ports_soon_in(folder);
                if let Some(port) = port.filter(|port| !own.contains(port)) {
                    return Err(format!("instance 1: nothing of your folder answers on port {port}"));
                }
                let port = port.or(own.first().copied()).ok_or("instance 1: nothing answers on a port: start a server with terminal.start first")?;
                let url = format!("http://127.0.0.1:{port}{}", path.as_deref().unwrap_or("/"));
                match &mut self.browser {
                    Some(browser) => browser.asked(json!({ "url": url, "width": width.unwrap_or(WIDE) })),
                    None => fetched(&url),
                }
            }
            Work::Press { on, .. } => self.on_page(json!({ "press": target(on) })),
            Work::Fill { on, text, .. } => self.on_page(json!({ "fill": target(on), "text": text })),
        }
    }

    /// The agent's folder on this computer, made when it is not there.
    fn made(&self, folder: &str) -> Result<PathBuf, String> {
        let folder = self.home.join(folder.strip_prefix(HOME).unwrap().trim_matches('/'));
        std::fs::create_dir_all(&folder).map_err(|problem| problem.to_string())?;
        Ok(folder)
    }

    /// Starts a shell command as the machine runs it, in a process group of its own.
    fn spawned(&mut self, folder: &str, command: &str, written_to: &Path) -> Result<Child, String> {
        let port = self.port_of(folder);
        let folder = self.made(folder)?;
        let here = self.home.to_str().unwrap();
        let out = std::fs::File::create(written_to).map_err(|problem| problem.to_string())?;
        let script = format!("{{ {}\n}} 2>&1", command.replace("/tmp", &format!("{here}/tmp")).replace(HOME, here));
        let child = fenced(here, &script)
            .current_dir(folder)
            .env("HOME", &self.home)
            // What the machine has, and not all that this computer has.
            .env("PATH", format!("{here}/tmp/bin:/usr/bin:/bin:/usr/sbin:/sbin"))
            .env("TMPDIR", self.home.join("tmp"))
            .env("PYTHONUNBUFFERED", "1")
            .env("PORT", port.to_string())
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map_err(|problem| problem.to_string())?;
        self.groups.push(child.id());
        Ok(child)
    }

    /// A command is over: its group is kept only while something it left behind goes on.
    fn is_over(&mut self, command: u32) {
        self.groups.retain(|group| *group != command || signal("0", *group));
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
        if code.is_none() {
            end_all(child.id());
        }
        self.is_over(child.id());
        let words = end_of(self.read_back(&written));
        match code {
            Some(0) => Ok(format!("instance 1: {words}[exit 0]")),
            Some(code) => Err(format!("instance 1: {words}[exit {code}]")),
            None => Err(format!("instance 1: {words}[stopped: it was given {MOST_SECONDS} s]")),
        }
    }

    /// A free one, when the folder has none yet.
    fn port_of(&mut self, folder: &str) -> u16 {
        let free = || TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap().port();
        *self.given.entry(folder.to_string()).or_insert_with(free)
    }

    fn log(&self, (folder, name): &Key) -> PathBuf {
        self.home.join(format!("tmp/run-{}-{name}", folder.replace('/', "-")))
    }

    fn start(&mut self, folder: &str, name: &str, command: &str) -> Result<String, String> {
        let is_name = !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_');
        if !is_name {
            return Err(format!("instance 1: {name:?} is not a name: letters, digits, - and _"));
        }
        let key = key(folder, name);
        if self.started.get_mut(&key).is_some_and(|before| before.child.try_wait().is_ok_and(|ended| ended.is_none())) {
            return Err(format!("instance 1: {name} runs already: stop it first"));
        }
        let child = self.spawned(folder, command, &self.log(&key))?;
        self.started.insert(key.clone(), Started { child, command: command.into(), began: Instant::now(), is_suspended: false });
        // As a real machine looks at it first: until it says or serves something, for ten seconds at most (a slow computer needs some).
        std::thread::sleep(Duration::from_millis(700));
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(10) && self.told(&key)["state"] == "running" && self.written(&key).is_empty() && self.ports_in(folder).is_empty() {
            std::thread::sleep(Duration::from_millis(50));
        }
        match self.told(&key)["code"].as_i64() {
            Some(code) => Err(format!("instance 1: {name} ended at once with exit code {code}:\n{}", self.written(&key))),
            None => Ok(format!("instance 1: {name} runs")),
        }
    }

    fn known(&mut self, folder: &str, name: &str) -> Result<&mut Started, String> {
        let names = self.started.keys().filter(|(of, _)| of == folder).map(|(_, name)| name.as_str()).collect::<Vec<_>>().join(", ");
        self.started.get_mut(&key(folder, name)).ok_or(format!("instance 1: nothing was started as {name} (there is: {names})"))
    }

    fn written(&self, key: &Key) -> String {
        let words = self.read_back(&self.log(key));
        let lines: Vec<&str> = words.lines().collect();
        lines[lines.len().saturating_sub(100)..].join("\n")
    }

    fn signalled(&mut self, folder: &str, name: &str, with: &str, said: &str) -> Result<String, String> {
        let started = self.known(folder, name)?;
        started.is_suspended = with == "STOP";
        signal(with, started.child.id());
        Ok(format!("instance 1: {name} {said}"))
    }

    /// One started command as the machine tells of it.
    fn told(&mut self, key: &Key) -> Value {
        let words = self.written(key);
        let lines: Vec<&str> = words.lines().collect();
        let started = self.started.get_mut(key).unwrap();
        // One ended by a signal has no code of its own: a shell says 128 and the signal's number.
        let code = started.child.try_wait().unwrap().map(|ended| ended.code().unwrap_or(137));
        let state = match code {
            Some(_) => "ended",
            None if started.is_suspended => "suspended",
            None => "running",
        };
        let ports = if code.is_none() { ports(started.child.id()) } else { Vec::new() };
        json!({ "name": key.1, "command": started.command, "folder": key.0, "state": state, "code": code, "ports": ports, "seconds": started.began.elapsed().as_secs(), "last": lines[lines.len().saturating_sub(5)..] })
    }

    fn ports_in(&self, folder: &str) -> Vec<u16> {
        self.started.iter().filter(|((of, _), _)| of == folder).flat_map(|(_, started)| ports(started.child.id())).collect()
    }

    /// The same, waited for while something that was started goes on: on a slow computer a server needs seconds to begin.
    fn ports_soon_in(&mut self, folder: &str) -> Vec<u16> {
        let began = Instant::now();
        loop {
            let ports = self.ports_in(folder);
            let goes_on = self.started.iter_mut().any(|((of, _), started)| of == folder && !started.is_suspended && started.child.try_wait().is_ok_and(|ended| ended.is_none()));
            if !ports.is_empty() || !goes_on || began.elapsed() > Duration::from_secs(20) {
                return ports;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn on_page(&mut self, asked: Value) -> Result<String, String> {
        self.browser.as_mut().ok_or("instance 1: this preview gives a page's text only: nothing can be pressed or filled in")?.asked(asked)
    }
}

fn key(folder: &str, name: &str) -> Key {
    (folder.to_string(), name.to_string())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_still_goes_on_is_ended_with_the_machine() {
        let home = std::env::temp_dir().join(format!("dry-stand-in-{}-groups", std::process::id()));
        std::fs::create_dir_all(home.join("tmp")).unwrap();
        let home = home.canonicalize().unwrap();
        let mut machine = Machine { home: home.clone(), started: BTreeMap::new(), given: BTreeMap::new(), groups: Vec::new(), browser: None };
        let mut runs = |command: &str| {
            let mut child = machine.spawned("/home/user/a", command, &home.join("tmp/written")).unwrap();
            child.wait().unwrap();
            machine.is_over(child.id());
            machine.groups.len()
        };
        assert_eq!((runs("echo one"), runs("sleep 60 &"), runs("echo two")), (0, 1, 1));
        let left = machine.groups[0];
        drop(machine);
        assert!((0..100).any(|_| !signal("0", left) || { std::thread::sleep(Duration::from_millis(20)); false }), "what was left behind is ended");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_command_that_is_ended_ends_with_all_it_was_just_beginning() {
        for n in 0..150 {
            // (It is always beginning something, and what it began is still there when it is looked for.)
            let mut child = Command::new("sh").args(["-c", "while :; do sleep 0.1 & sleep 0.001; done"]).process_group(0).spawn().unwrap();
            std::thread::sleep(Duration::from_millis(5 + n % 11));
            signal("KILL", child.id());
            child.wait().unwrap();
            end_all(child.id());
            assert!(!signal("0", child.id()), "after {n}");
        }
    }
}
