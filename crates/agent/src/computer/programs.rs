//! programs.rs: every command an agent has running on this computer: one that is waited for, and one
//! that goes on by itself under a name, such as a server. None outlives the app.
//!
//! One that goes on belongs to the folder it was started in: another folder may have a `web` of its own,
//! and neither reads or stops the other's. Each folder has a port of its own too, that nobody else had
//! when it was given: its commands have it as `$PORT`.
//!
//! ```text
//! run(command)        ─► a group ─► its end, a stop, or its time ─► the group is killed ─► what it wrote
//! start(web, command) ─► a thread begins its group, and waits for its end ─► suspended, resumed, stopped by name
//! end_all()           ─► every group is killed, and no other begins
//! ```

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal};
use serde_json::{Value, json};

use super::left;
use super::shell::{LOOK, Shell, Tail, ended, group, has_ended, signal, started};
use crate::Stop;

/// The most letters a command's output is given back with: its end.
const MOST_BACK: usize = 16 * 1024;
/// How long one that starts is waited for, until it listens on a port or ends.
const FIRST_LOOK: Duration = Duration::from_secs(3);
/// How long one that is asked to end may take.
const ENDS: Duration = Duration::from_secs(3);
const LINES: usize = 100;
const LAST_LINES: usize = 5;

/// All that runs. One for the whole app: what one agent started, the person's page stops.
#[derive(Default)]
pub struct Programs {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    is_over: bool,
    /// Of each command that is waited for or goes on, by its number: when it began.
    groups: BTreeMap<i32, String>,
    /// The file that says so, for the next app, should this one be killed.
    note: Option<PathBuf>,
    /// By the folder it was started in, and its name there.
    going_on: BTreeMap<(String, String), Arc<Run>>,
    /// The port that is a folder's own.
    ports: BTreeMap<String, u16>,
}

/// A command that goes on by itself.
struct Run {
    name: String,
    command: String,
    folder: String,
    group: Pid,
    began: Instant,
    tail: Tail,
    now: Mutex<Now>,
}

#[derive(Clone, Copy, PartialEq)]
enum Now {
    Running,
    Suspended,
    /// Its exit code, or none when a signal ended it; and after how long.
    Ended(Option<i32>, Duration),
}

impl Now {
    fn name(self) -> &'static str {
        match self {
            Now::Running => "running",
            Now::Suspended => "suspended",
            Now::Ended(..) => "ended",
        }
    }
}

type Came = Result<String, String>;

impl Programs {
    /// Runs a command to its end: what it wrote, and how it ended. `stop`: the person's.
    pub fn run(&self, shell: &Shell, folder: &str, command: &str, most: Duration, stop: &Stop) -> Came {
        let port = self.port_of(folder)?;
        let (mut child, tail) = self.begin(shell.in_folder(command, Path::new(folder))?.env("PORT", port.to_string()), stop)?;
        let began = Instant::now();
        let why = loop {
            if stop.stopped() {
                break Some("[stopped by the person]".to_string());
            }
            if has_ended(&child) {
                break None;
            }
            if began.elapsed() >= most {
                break Some(format!("[stopped: it was given {} s]", most.as_secs()));
            }
            std::thread::sleep(LOOK);
        };
        let code = self.end(&mut child);
        let (text, left_out) = tail.last(MOST_BACK);
        let first = if left_out > 0 { format!("[the first {left_out} letters are left out]\n") } else { String::new() };
        let is_fine = why.is_none() && code == Some(0);
        let line = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        let said = format!("{first}{text}{line}{}", why.unwrap_or_else(|| told_end(code)));
        if is_fine { Ok(said) } else { Err(said) }
    }

    /// Starts one, unless the app ends or the person stopped the request: seen under the one lock that
    /// `end_all` takes, so that none slips past it.
    fn begin(&self, command: &mut Command, stop: &Stop) -> Result<(Child, Tail), String> {
        let mut held = self.held.lock().unwrap();
        if held.is_over || stop.stopped() {
            return Err("not started: the person stopped it".to_string());
        }
        let (child, tail) = started(command)?;
        let pid = group(&child).as_raw_nonzero().get();
        held.groups.insert(pid, left::began(pid).unwrap_or_default());
        held.notes();
        Ok((child, tail))
    }

    fn end(&self, child: &mut Child) -> Option<i32> {
        // (Under the lock: `end_all` never signals a number that is free for another program again.)
        let mut held = self.held.lock().unwrap();
        held.groups.remove(&group(child).as_raw_nonzero().get());
        held.notes();
        ended(child)
    }

    /// Starts one that goes on by itself.
    pub fn start(self: &Arc<Self>, shell: &Shell, folder: &str, name: &str, command: &str, stop: &Stop) -> Came {
        let is_name = (1..=40).contains(&name.len()) && name.bytes().all(|letter| letter.is_ascii_alphanumeric() || b"-_".contains(&letter));
        if !is_name {
            return Err("give the run a name: letters, digits, - and _, at most 40".to_string());
        }
        if let Some(run) = self.known(folder, name).ok().filter(|run| !run.has_ended()) {
            return Err(format!("{name} is {} already: stop it first, or take another name", run.now().name()));
        }
        let port = self.free_port_of(folder)?;
        let mut whole = shell.in_folder(command, Path::new(folder))?;
        whole.env("PORT", port.to_string());
        let run = self.goes_on(whole, (folder, name, command), stop)?;
        first_look(&run)
    }

    /// Begins it in the thread that then waits for its end. (On Linux what holds a command ends it with the
    /// thread that began it, not with the app: the one that asked for a server is gone long before it.)
    fn goes_on(self: &Arc<Self>, mut whole: Command, (folder, name, command): (&str, &str, &str), stop: &Stop) -> Result<Arc<Run>, String> {
        let (programs, stop) = (self.clone(), stop.clone());
        let (folder, name, command) = (folder.to_string(), name.to_string(), command.to_string());
        let (tells, told) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut child, tail) = match programs.begin(&mut whole, &stop) {
                Ok(began) => began,
                Err(why) => return drop(tells.send(Err(why))),
            };
            let run = Arc::new(Run { name, command, folder, group: group(&child), began: Instant::now(), tail, now: Mutex::new(Now::Running) });
            programs.held.lock().unwrap().going_on.insert((run.folder.clone(), run.name.clone()), run.clone());
            let _ = tells.send(Ok(run.clone()));
            while !has_ended(&child) {
                std::thread::sleep(LOOK);
            }
            let mut now = run.now.lock().unwrap();
            *now = Now::Ended(programs.end(&mut child), run.began.elapsed());
        });
        told.recv().map_err(|_| "the command could not be started".to_string())?
    }

    /// The port that is this folder's own.
    pub fn port_of(&self, folder: &str) -> Result<u16, String> {
        let mut held = self.held.lock().unwrap();
        if let Some(port) = held.ports.get(folder) {
            return Ok(*port);
        }
        // The system names one that is free. (It may name one twice, while nobody listens on it.)
        let port = loop {
            let port = TcpListener::bind(("127.0.0.1", 0)).and_then(|free| free.local_addr()).map_err(|problem| format!("no port is free: {problem}"))?.port();
            if !held.ports.values().any(|given| *given == port) {
                break port;
            }
        };
        held.ports.insert(folder.to_string(), port);
        Ok(port)
    }

    /// The same for a server that begins: another, when a program that is not of this folder took it since.
    fn free_port_of(&self, folder: &str) -> Result<u16, String> {
        let port = self.port_of(folder)?;
        if TcpListener::bind(("127.0.0.1", port)).is_err() && !self.ports_in(folder).contains(&port) {
            self.held.lock().unwrap().ports.remove(folder);
        }
        self.port_of(folder)
    }

    fn known(&self, folder: &str, name: &str) -> Result<Arc<Run>, String> {
        let runs = self.of(folder);
        let names: Vec<&str> = runs.iter().map(|run| run.name.as_str()).collect();
        let there = if names.is_empty() { "is none".to_string() } else { format!("are: {}", names.join(", ")) };
        runs.iter().find(|run| run.name == name).cloned().ok_or_else(|| format!("no run of this folder is called {name}. There {there}"))
    }

    fn of(&self, folder: &str) -> Vec<Arc<Run>> {
        self.held.lock().unwrap().going_on.values().filter(|run| run.folder == folder).cloned().collect()
    }

    /// Every one that was started so in `folder`, for the page and the agent's next prompt; and the ports
    /// they listen on. (A port of any other program on this computer is not theirs to tell.)
    pub fn listed(&self, folder: &str) -> (Vec<Value>, Vec<u16>) {
        let runs = self.of(folder);
        let ports = ports(&runs);
        let listed = runs.iter().map(|run| run.told(&ports)).collect();
        let mut listening: Vec<u16> = ports.into_iter().map(|(_, port)| port).collect();
        listening.sort_unstable();
        listening.dedup();
        (listed, listening)
    }

    /// The ports that what goes on in `folder` listens on, those of the newest first.
    pub fn ports_in(&self, folder: &str) -> Vec<u16> {
        let mut runs = self.of(folder);
        runs.sort_by_key(|run| std::cmp::Reverse(run.began));
        let ports = ports(&runs);
        runs.iter().flat_map(|run| run.its(&ports)).collect()
    }

    pub fn output(&self, folder: &str, name: &str) -> Came {
        let run = self.known(folder, name)?;
        let said = run.lines(LINES);
        Ok(format!("{}\n[{}]", if said.is_empty() { "(it wrote nothing)" } else { &said }, run.stands()))
    }

    pub fn suspend(&self, folder: &str, name: &str) -> Came {
        self.known(folder, name)?.turn(Now::Running, Signal::STOP, Now::Suspended)
    }

    pub fn resume(&self, folder: &str, name: &str) -> Came {
        self.known(folder, name)?.turn(Now::Suspended, Signal::CONT, Now::Running)
    }

    /// Asks one to end, and ends it when it does not.
    pub fn stop(&self, folder: &str, name: &str) -> Came {
        let run = self.known(folder, name)?;
        if run.has_ended() {
            return Ok(format!("{name} had ended already"));
        }
        // (One that is suspended hears nothing until it goes on.)
        run.signal(Signal::TERM);
        run.signal(Signal::CONT);
        if !run.ends_within(ENDS) {
            run.signal(Signal::KILL);
        }
        if run.ends_within(ENDS) { Ok(format!("{name} is stopped")) } else { Err(format!("{name} does not end")) }
    }

    /// The app ends: so does every command, with all it started, and no other begins.
    pub fn end_all(&self) {
        let mut held = self.held.lock().unwrap();
        held.is_over = true;
        held.groups.keys().filter_map(|group| Pid::from_raw(*group)).for_each(|group| signal(group, Signal::KILL));
        held.groups.clear();
        held.notes();
    }

    /// From here on `file` says what runs. First, what an app that was killed left running is ended: how many.
    pub fn note_in(&self, file: &Path) -> usize {
        let mut held = self.held.lock().unwrap();
        let is_new = held.note.as_deref() != Some(file);
        // (What runs here is said in one file alone: the one before would name programs of an app that still is.)
        if let Some(before) = held.note.replace(file.to_path_buf()).filter(|_| is_new) {
            left::note(&before, &BTreeMap::new());
        }
        let ended = if is_new { left::end(file) } else { 0 };
        held.notes();
        ended
    }
}

impl Held {
    fn notes(&self) {
        if let Some(file) = &self.note {
            left::note(file, &self.groups);
        }
    }
}

/// How one that was just started does, once it listens, ends, or has had its time.
fn first_look(run: &Arc<Run>) -> Came {
    let began = Instant::now();
    while !run.has_ended() && began.elapsed() < FIRST_LOOK {
        let ports: Vec<String> = ports(std::slice::from_ref(run)).iter().map(|(_, port)| port.to_string()).collect();
        if !ports.is_empty() {
            return Ok(format!("{} runs, and listens on port {}", run.name, ports.join(", ")));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if run.has_ended() {
        run.tail.closed(); // its last words may still be on their way
    }
    let said = run.lines(LINES);
    match run.now() {
        Now::Ended(Some(0), _) => Ok(format!("{} ended at once [exit 0]\n{said}", run.name)),
        Now::Ended(code, _) => Err(format!("{} ended at once {}\n{said}", run.name, told_end(code))),
        _ => Ok(format!("{} runs. It listens on no port yet.\n{said}", run.name)),
    }
}

fn told_end(code: Option<i32>) -> String {
    code.map_or("[stopped by a signal]".to_string(), |code| format!("[exit {code}]"))
}

impl Run {
    fn now(&self) -> Now {
        *self.now.lock().unwrap()
    }

    fn has_ended(&self) -> bool {
        matches!(self.now(), Now::Ended(..))
    }

    fn ends_within(&self, most: Duration) -> bool {
        let began = Instant::now();
        while !self.has_ended() && began.elapsed() < most {
            std::thread::sleep(LOOK);
        }
        self.has_ended()
    }

    /// (Not once it ended: its number may be another program's by then.)
    fn signal(&self, with: Signal) {
        let now = self.now.lock().unwrap();
        if !matches!(*now, Now::Ended(..)) {
            signal(self.group, with);
        }
    }

    fn turn(&self, from: Now, with: Signal, to: Now) -> Came {
        let mut now = self.now.lock().unwrap();
        if *now != from {
            return Err(format!("{} is {}, not {}", self.name, now.name(), from.name()));
        }
        signal(self.group, with);
        *now = to;
        Ok(format!("{} is {}", self.name, to.name()))
    }

    fn lines(&self, most: usize) -> String {
        let text = self.tail.text();
        let lines: Vec<&str> = text.trim_end().lines().collect();
        let last = lines[lines.len().saturating_sub(most)..].join("\n");
        last.chars().skip(last.chars().count().saturating_sub(MOST_BACK)).collect()
    }

    fn stands(&self) -> String {
        match self.now() {
            Now::Ended(code, _) => format!("ended {}", told_end(code)),
            now => now.name().to_string(),
        }
    }

    /// Its own among these ports.
    fn its(&self, ports: &[(i32, u16)]) -> Vec<u16> {
        ports.iter().filter(|(group, _)| *group == self.group.as_raw_nonzero().get()).map(|(_, port)| *port).collect()
    }

    /// As `unkernel/runs.mjs` tells of one.
    fn told(&self, ports: &[(i32, u16)]) -> Value {
        let now = self.now();
        let (code, lasted) = if let Now::Ended(code, lasted) = now { (code, lasted) } else { (None, self.began.elapsed()) };
        let last = self.lines(LAST_LINES);
        json!({
            "name": self.name, "command": self.command, "folder": self.folder, "state": now.name(), "code": code,
            "ports": self.its(ports), "seconds": lasted.as_secs(), "last": last.lines().collect::<Vec<_>>(),
        })
    }
}

/// The ports the groups of these listen on: the system's own program tells it, on a Mac and on Linux
/// where it is installed. Without it a run shows no port.
fn ports(runs: &[Arc<Run>]) -> Vec<(i32, u16)> {
    let groups: Vec<String> = runs.iter().filter(|run| !run.has_ended()).map(|run| run.group.as_raw_nonzero().to_string()).collect();
    if groups.is_empty() {
        return Vec::new();
    }
    let program = if Path::new("/usr/sbin/lsof").exists() { "/usr/sbin/lsof" } else { "lsof" };
    let asked = Command::new(program).args(["-a", "-w", "-nP", "-iTCP", "-sTCP:LISTEN", "-g", &groups.join(","), "-Fgn"]).output();
    asked.map(|said| read_ports(&String::from_utf8_lossy(&said.stdout))).unwrap_or_default()
}

/// `p41`, `g40`, `n127.0.0.1:8000`: a program, its group, and one address it listens on.
fn read_ports(said: &str) -> Vec<(i32, u16)> {
    let (mut group, mut found) = (None, Vec::new());
    for line in said.lines() {
        if let Some(number) = line.strip_prefix('g') {
            group = number.parse().ok();
        } else if let Some(address) = line.strip_prefix('n') {
            found.extend(group.zip(address.rsplit_once(':').and_then(|(_, port)| port.parse().ok())));
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;

    const MINUTE: Duration = Duration::from_secs(60);

    fn shell() -> Shell {
        Shell { program: "/bin/sh".into(), path: "/usr/bin:/bin:/usr/sbin:/sbin".into(), held: None }
    }

    /// Whether a program of this number is there.
    fn is_there(number: &str) -> bool {
        Command::new("/bin/kill").args(["-0", number.trim()]).stderr(std::process::Stdio::null()).status().unwrap().success()
    }

    fn wait_for(path: &Path) -> String {
        for _ in 0..500 {
            match std::fs::read_to_string(path) {
                Ok(text) if text.ends_with('\n') => return text,
                _ => std::thread::sleep(LOOK),
            }
        }
        panic!("{} was not written", path.display());
    }

    #[test]
    fn a_command_gives_what_it_wrote_in_order_and_how_it_ended() {
        let scratch = Scratch::new("programs-run");
        let (programs, folder) = (Programs::default(), scratch.path.to_str().unwrap());
        let run = |command: &str| programs.run(&shell(), folder, command, MINUTE, &Stop::new());
        assert_eq!(run("echo one; echo two >&2; echo three").unwrap(), "one\ntwo\nthree\n[exit 0]");
        assert_eq!(run("printf no; exit 3").unwrap_err(), "no\n[exit 3]");
        assert!(run("pwd").unwrap().contains("programs-run"));
        assert!(run("yes | head -c 200000").unwrap().starts_with("[the first 183616 letters are left out]\n"));
        let long = programs.run(&shell(), folder, "sleep 60", Duration::from_secs(1), &Stop::new());
        assert_eq!(long.unwrap_err(), "[stopped: it was given 1 s]");
    }

    #[test]
    fn after_a_stop_the_command_and_all_it_started_are_gone() {
        let scratch = Scratch::new("programs-stop");
        let (programs, stop) = (Programs::default(), Stop::new());
        let told = scratch.path.join("numbers");
        let numbers = std::thread::scope(|threads| {
            let running = threads.spawn(|| programs.run(&shell(), scratch.path.to_str().unwrap(), "sleep 300 & sh -c 'trap \"\" TERM; sleep 301' & echo $$ $! > numbers; wait", MINUTE, &stop));
            let numbers = wait_for(&told);
            assert!(numbers.split_whitespace().all(is_there), "{numbers}");
            stop.stop();
            assert_eq!(running.join().unwrap().unwrap_err(), "[stopped by the person]");
            numbers
        });
        // (The system lets go of a killed program a moment after.)
        std::thread::sleep(Duration::from_millis(300));
        assert!(!numbers.split_whitespace().any(is_there), "{numbers}");
        assert!(programs.held.lock().unwrap().groups.is_empty());
    }

    #[test]
    fn what_a_command_leaves_behind_is_ended_with_it() {
        let scratch = Scratch::new("programs-left");
        let programs = Programs::default();
        programs.run(&shell(), scratch.path.to_str().unwrap(), "sleep 300 & echo $! > number", MINUTE, &Stop::new()).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!is_there(&wait_for(&scratch.path.join("number"))));
    }

    #[test]
    fn a_command_that_was_stopped_before_it_began_never_runs() {
        let scratch = Scratch::new("programs-never");
        let (programs, stop) = (Arc::new(Programs::default()), Stop::new());
        stop.stop();
        let folder = scratch.path.to_str().unwrap();
        assert!(programs.run(&shell(), folder, "touch ran", MINUTE, &stop).unwrap_err().contains("not started"));
        assert!(programs.start(&shell(), folder, "web", "touch ran", &stop).unwrap_err().contains("not started"));
        assert!(!scratch.path.join("ran").exists());
    }

    #[test]
    fn one_that_goes_on_is_listed_with_its_port_held_let_go_on_and_stopped() {
        let scratch = Scratch::new("programs-goes-on");
        let programs = Arc::new(Programs::default());
        let folder = scratch.path.to_str().unwrap();
        let start = |name: &str, command: &str| programs.start(&shell(), folder, name, command, &Stop::new());
        assert!(start("bad name", "ls").unwrap_err().contains("give the run a name"));
        assert!(start("gone", "echo no; exit 3").unwrap_err().contains("gone ended at once [exit 3]\nno"));
        let serve = "import socket,time\ns=socket.socket(); s.bind(('127.0.0.1',0)); s.listen(); print('ready', flush=True); time.sleep(300)";
        assert!(start("web", &format!("python3 -c \"{serve}\"")).unwrap().starts_with("web runs, and listens on port "));
        assert!(start("web", "ls").unwrap_err().contains("web is running already"));
        let (listed, listening) = programs.listed(folder);
        let web = listed.iter().find(|run| run["name"] == "web").unwrap();
        assert_eq!((web["state"].as_str(), web["ports"][0].as_u64(), web["last"][0].as_str()), (Some("running"), Some(u64::from(listening[0])), Some("ready")));
        assert_eq!((programs.ports_in(folder), programs.ports_in("/elsewhere")), (listening, vec![]));
        assert_eq!(programs.suspend(folder, "web").unwrap(), "web is suspended");
        assert!(programs.suspend(folder, "web").unwrap_err().contains("not running"));
        assert_eq!(programs.output(folder, "web").unwrap(), "ready\n[suspended]");
        assert_eq!(programs.resume(folder, "web").unwrap(), "web is running");
        programs.suspend(folder, "web").unwrap();
        assert_eq!(programs.stop(folder, "web").unwrap(), "web is stopped");
        assert_eq!(programs.stop(folder, "web").unwrap(), "web had ended already");
        assert!(programs.stop(folder, "cat").unwrap_err().contains("There are: gone, web"));
        assert_eq!(programs.listed(folder).1, Vec::<u16>::new());
    }

    /// Whoever asks for a server is a thread that ends with its answer; the server goes on.
    #[test]
    fn a_held_one_goes_on_when_the_thread_that_asked_for_it_has_ended() {
        if crate::computer::hold::why_it_cannot_hold().is_some() {
            return; // nothing holds a command on this computer
        }
        let scratch = Scratch::new("programs-held");
        let programs = Arc::new(Programs::default());
        let folder = scratch.path.join("in");
        std::fs::create_dir(&folder).unwrap();
        let folder = folder.to_str().unwrap();
        let held = crate::computer::hold::Held { writes: vec![folder.into()], ..Default::default() };
        let shell = Shell { held: Some(held), ..shell() };
        std::thread::scope(|threads| threads.spawn(|| programs.start(&shell, folder, "web", "echo up; sleep 300", &Stop::new())).join().unwrap()).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(programs.output(folder, "web").unwrap(), "up\n[running]");
        assert_eq!(programs.stop(folder, "web").unwrap(), "web is stopped");
    }

    #[test]
    fn a_run_is_its_folders_and_no_other_reads_holds_or_stops_it() {
        let scratch = Scratch::new("programs-whose");
        let programs = Arc::new(Programs::default());
        let folders = ["ada", "bob"].map(|name| scratch.path.join(name).to_str().unwrap().to_string());
        folders.iter().for_each(|folder| std::fs::create_dir(folder).unwrap());
        let [ada, bob] = folders.each_ref().map(String::as_str);
        let start = |folder: &str| programs.start(&shell(), folder, "web", "echo $PORT; sleep 300", &Stop::new());
        start(ada).unwrap();
        for came in [programs.output(bob, "web"), programs.suspend(bob, "web"), programs.resume(bob, "web"), programs.stop(bob, "web")] {
            assert_eq!(came.unwrap_err(), "no run of this folder is called web. There is none");
        }
        start(bob).unwrap();
        programs.stop(bob, "web").unwrap();
        assert_eq!((programs.listed(ada).0.len(), programs.output(ada, "web").unwrap()), (1, format!("{}\n[running]", programs.port_of(ada).unwrap())));
        assert!(programs.output(bob, "web").unwrap().contains(&programs.port_of(bob).unwrap().to_string()));
        assert_ne!(programs.port_of(ada), programs.port_of(bob));
        programs.end_all();
    }

    #[test]
    fn a_port_that_another_program_took_is_given_up_for_one_that_is_free() {
        let scratch = Scratch::new("programs-port");
        let programs = Arc::new(Programs::default());
        let folder = scratch.path.to_str().unwrap();
        let port = programs.port_of(folder).unwrap();
        assert_eq!(programs.run(&shell(), folder, "echo $PORT", MINUTE, &Stop::new()).unwrap(), format!("{port}\n[exit 0]"));
        assert_eq!(programs.free_port_of(folder).unwrap(), port);
        let _other = TcpListener::bind(("127.0.0.1", port)).unwrap();
        assert_ne!(programs.free_port_of(folder).unwrap(), port);
    }

    #[test]
    fn the_file_of_what_runs_ends_none_of_the_programs_of_an_app_that_still_is() {
        let scratch = Scratch::new("programs-noted");
        let programs = Arc::new(Programs::default());
        let folder = scratch.path.to_str().unwrap();
        let [one, two] = ["one", "two"].map(|name| scratch.path.join(name));
        programs.note_in(&one);
        programs.start(&shell(), folder, "long", "sleep 300", &Stop::new()).unwrap();
        assert!(one.exists());
        assert_eq!((programs.note_in(&two), programs.note_in(&one)), (0, 0));
        assert!(programs.output(folder, "long").unwrap().contains("[running]"));
        programs.end_all();
    }

    #[test]
    fn when_the_app_ends_every_command_ends_and_none_begins() {
        let scratch = Scratch::new("programs-over");
        let programs = Arc::new(Programs::default());
        let folder = scratch.path.to_str().unwrap();
        programs.start(&shell(), folder, "long", "sleep 300 & echo $! > number; wait", &Stop::new()).unwrap();
        let number = wait_for(&scratch.path.join("number"));
        programs.end_all();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!is_there(&number));
        assert!(programs.start(&shell(), folder, "more", "ls", &Stop::new()).is_err());
    }

    #[test]
    fn a_port_is_told_with_the_group_that_listens_on_it() {
        assert_eq!(read_ports("p41\ng40\nf3\nn127.0.0.1:8000\nf4\nn[::1]:8000\np51\ng50\nn*:5173\n"), [(40, 8000), (50, 5173)]);
        assert_eq!(read_ports("nonsense\n\né\n"), []);
    }
}
