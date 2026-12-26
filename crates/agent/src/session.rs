//! A run inside a program's own session (`dry_core::engine::wire::session`):
//! the program is started once, does all its thinking, and calls the
//! engine's tools through a small MCP server kept here for it.
//!
//! ```text
//!   the run wants the model
//!     ├─ none is open, or it waits for other calls than these ──► started: its instructions, the tools, what was said
//!     └─ it waits for just these calls ──► they are answered, and it goes on
//!                 │
//!                 ▼  each line it writes: shown as it comes
//!   it calls ──► the answer so far; it is kept open, waiting, while the run does its calls (and asks the person)
//!   it replied, failed, or was stopped ──► the answer, or why; it is ended with all it started
//! ```
//!
//! One that reads as it goes (`wire::talks`) stays open after its reply too,
//! and is told only what is new:
//!
//! ```text
//!   it waits for these calls ──► their results, and what was said meanwhile as words of the person's own
//!   it replied, and rests    ──► what is said next
//!   it is at an answer that nobody waits for any more ──► told to end that, then what is said now
//!   it is gone (ended, killed, the app was closed) ──► the same session by its name (`goes_on_as`), told what
//!                                                      it cannot know; where that is gone too, a new one told all
//! ```
//!
//! What it calls is only ever done by the run. The server here lists the
//! tools and hands back what the run found, once it has; until then it
//! sends a sign of life, as a call may wait for the person for hours.
//!
//! The server is on this computer only (127.0.0.1), at a port the system
//! picks, and answers nobody without the key, which is new for each session
//! and is given to the program alone, in the variable `DRY_TOOLS_KEY`.
//!
//! The program gets the environment this app has, as `program.rs` says why,
//! and starts in a new empty folder, so it finds no project there.
//!
//! ## With its own tools
//!
//! An engine whose file says `its-own` lets the program work as it does in a
//! terminal (`ask_its_own`, `call`, `say`), in the folder of the run:
//!
//! ```text
//!   it calls a tool of its own ──► the answer so far; the run has a step for it, which waits here (`call`)
//!     ├─ it asks whether it may ──► Heard::Asks: the person is asked ──► their answer goes back to it
//!     └─ it did it              ──► Heard::CameBack
//!   the person says something in the middle ──► written to it at once; it reads it after what it is at
//!   it replied ──► it stays open for the next words, and is ended after a while (`RESTS`)
//!   ended, stopped, or the app was closed ──► the next words go on with the same session, by its name
//! ```
//!
//! Its questions and their answers go over its own input and output, and not
//! through the server here: a call to a server may be given up after a time,
//! and a person may take a day. The server gives it dry's tools, as above.
//!
//! What it started is found by the variable `DRY_SESSION`, which every
//! program it starts is given in turn, so a stop ends also what left its
//! group.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use dry_core::engine::wire::Growing;
use dry_core::engine::wire::session::{self as wire, Came, Following, SERVER};
use dry_core::engine::{Call, Endpoint, Heard, Request, Run, Turn, cut_to_most, split};
use dry_core::mcp::{Message, Outcome, Part, Server, Tool};
use serde_json::{Value, json};

use crate::stop::Stop;
use crate::transport::Reply;

/// How often a wait looks at the stop flag.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// How often a call that waits says it is still there.
const SIGN_OF_LIFE: Duration = Duration::from_secs(10);

/// How much of what it wrote as errors is told when it ends without a reply.
const MOST_OF_ITS_ERRORS: usize = 600;

/// How long that is waited for once it has ended: something it started may
/// hold it open for good.
const ERRORS_COME_IN: Duration = Duration::from_secs(1);

/// The most a request to the server here may be, and one line of its head.
const MOST_ASKED: usize = 16 * 1024 * 1024;
const MOST_HEAD: u64 = 64 * 1024;

/// How long one with its own tools stays open after its reply. One that has
/// something at work of its own stays open for it.
const RESTS: Duration = Duration::from_secs(30 * 60);

/// The same for one with our tools alone: its memory is given back, and its
/// next words begin it again by its name.
const SLEEPS: Duration = Duration::from_secs(5 * 60);

/// How long one is given to end what it is at, and to have read a line, and
/// how long another job may still be with it.
const TO_LET_GO: Duration = Duration::from_secs(10);
const TO_HAVE_READ: Duration = Duration::from_millis(1500);

/// Marks what a session started, in the environment.
const MARK: &str = "DRY_SESSION";

/// How the folder of what it is given is named, before the same mark: it
/// stands in its line, and so finds one whose environment nobody may read.
const FOLDER: &str = "dry-session-";

/// What one is told when it goes on with an earlier session in the middle.
const GO_ON: &str = include_str!("../../../engines/parts/go-on.md");

/// Every session there is, by its run.
static OPEN: Mutex<BTreeMap<String, Slot>> = Mutex::new(BTreeMap::new());

struct Slot {
    /// `None` while a job of its run is with it.
    open: Option<Open>,
    pen: Option<Arc<Pen>>,
    /// Which time it was put back, so a wait knows whether it is still that one.
    put_back: u64,
}

// (A lock is "poisoned" when a thread crashed while holding it. What is
// kept here is whole after each change, so it is used as it is.)
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ask the program `endpoint` names, in the session of the run `id`.
/// `program` is its file, as it was found on this computer.
pub fn ask(id: &str, program: &Path, endpoint: &Endpoint, request: &Request, stop: &Stop, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
    let (body, talks) = (&request.body, wire::talks(endpoint));
    let has_news = !news(body).is_empty() && body["results"].as_array().is_none_or(Vec::is_empty);
    let earlier = if talks { take_when_free(id) } else { take(id) };
    // (One that waits for something else is dropped, which ends it.)
    let earlier = earlier.and_then(|mut open| {
        if open.waits_for(body) {
            open.goes_on_with_results(body);
            return Some(open);
        }
        // (`is_at_rest` ends what it is still at, for which nobody waits any more.)
        let goes_on = talks && has_news && open.given == Open::given(endpoint, body) && open.is_at_rest();
        goes_on.then(|| {
            open.is_told(&news(body));
            open
        })
    });
    let open = match earlier {
        Some(open) => Ok(open),
        None => Open::start(program, endpoint, body, None, body["goes_on_as"].as_str().filter(|_| talks)),
    };
    let mut open = open.inspect_err(|_| forget(id))?;
    is_with(id, &open);
    let mut came = open.listen(stop, grows);
    // Its earlier session is not there any more: a new one is told everything.
    if came.is_err() && !stop.stopped() && open.goes_on_with_another && !open.following.has_begun() {
        drop(open);
        open = Open::start(program, endpoint, body, None, None).inspect_err(|_| forget(id))?;
        is_with(id, &open);
        came = open.listen(stop, grows);
    }
    // It broke off in the middle, by no word of its own: once more, by its name.
    if came.is_err() && !stop.stopped() && talks && open.broke_off()
        && let Some(name) = open.following.session().map(str::to_string)
    {
        drop(open);
        let mut again = body.clone();
        again["was_cut_off"] = json!(true);
        open = Open::start(program, endpoint, &again, None, Some(&name)).inspect_err(|_| forget(id))?;
        is_with(id, &open);
        came = open.listen(stop, grows);
    }
    match came {
        Ok((mut body, goes_on)) => {
            if let Some(name) = body["goes_on_as"].as_str() {
                body["goes_on_as"] = json!(format!("{name} {}", mark_of(&open.desk.key)));
            }
            body["is_new"] = json!(std::mem::take(&mut open.is_new));
            open.has_answered = true;
            if !goes_on && !talks {
                drop(open);
                forget(id);
            } else {
                let put_back = put_back(id, open);
                if talks && !goes_on {
                    end_after_a_rest(id.to_string(), put_back, SLEEPS);
                }
            }
            Ok(Reply { status: 200, body: body.to_string() })
        }
        // (Only this answer was let go of: it goes on with what is said next. One that never
        // answered is known to nobody by its name, so it is ended.)
        Err(why) if talks && stop.stopped() && open.has_answered => {
            let put_back = put_back(id, open);
            end_after_a_rest(id.to_string(), put_back, SLEEPS);
            Err(why)
        }
        Err(why) => {
            drop(open);
            forget(id);
            Err(why)
        }
    }
}

/// What one that goes on is told now: what the app has to say, and the person.
fn news(body: &Value) -> String {
    let told = body["tells"].as_str().filter(|told| !told.is_empty());
    told.into_iter().chain(body["more"].as_array().into_iter().flatten().filter_map(Value::as_str)).collect::<Vec<_>>().join("\n\n")
}

/// The session of a run once no other job is with it: one that was let go of
/// is put back a moment later.
fn take_when_free(id: &str) -> Option<Open> {
    let since = Instant::now();
    loop {
        let is_out = held(&OPEN).get(id).is_some_and(|slot| slot.open.is_none());
        if !is_out || since.elapsed() > TO_LET_GO {
            return take(id);
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// The session of a run, taken out for one job.
fn take(id: &str) -> Option<Open> {
    held(&OPEN).get_mut(id)?.open.take()
}

/// A job is with this session: an end meanwhile is seen when it is put back.
fn is_with(id: &str, open: &Open) {
    let mut all = held(&OPEN);
    let slot = all.entry(id.to_string()).or_insert(Slot { open: None, pen: None, put_back: 0 });
    slot.pen = open.pen.clone();
}

/// Put it back until its run wants something again. One that was ended
/// meanwhile is ended now.
fn put_back(id: &str, open: Open) -> u64 {
    let mut all = held(&OPEN);
    let Some(slot) = all.get_mut(id) else {
        drop(all);
        drop(open);
        return 0;
    };
    slot.put_back += 1;
    slot.open = Some(open);
    slot.put_back
}

fn forget(id: &str) {
    let gone = held(&OPEN).remove(id);
    drop(gone);
}

/// End the session of one run: it was stopped. Says whether there was one.
pub fn end(id: &str) -> bool {
    // (Taken out first: ending it takes a moment, and others are asked for.)
    let slot = held(&OPEN).remove(id);
    slot.is_some()
}

/// What a session with its own tools goes by besides.
pub struct Own<'a> {
    /// Where it works.
    pub folder: &'a Path,
    pub run: &'a Run,
}

/// What came of a call the program does itself.
#[derive(Debug, PartialEq)]
pub struct Done {
    pub heard: Heard,
    /// The file it says it wrote, and what was in it before.
    pub wrote: Option<(String, Option<String>)>,
}

impl Done {
    fn failed(words: &str) -> Done {
        Done { heard: Heard::CameBack { words: words.to_string(), failed: true }, wrote: None }
    }
}

/// As `ask`, of a program that works with its own tools.
pub fn ask_its_own(id: &str, program: &Path, endpoint: &Endpoint, request: &Request, own: &Own, stop: &Stop, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
    let body = &request.body;
    let given = Open::given(endpoint, body);
    // (`then_some`: one that is over, or was started with something else, is dropped here.)
    let earlier = take(id).and_then(|mut open| (open.given == given && !open.is_over()).then_some(open));
    let mut open = match earlier {
        Some(mut open) => {
            open.settle(own.run);
            open.say_more(body);
            open
        }
        None => Open::start(program, endpoint, body, Some(own), wire::id_of(own.run)).inspect_err(|_| forget(id))?,
    };
    is_with(id, &open);
    let mut came = open.listen(stop, grows);
    // Its earlier session is not there any more: a new one is told everything.
    if came.is_err() && !stop.stopped() && open.goes_on_with_another && !open.following.has_begun() {
        drop(open);
        open = Open::start(program, endpoint, body, Some(own), None).inspect_err(|_| forget(id))?;
        is_with(id, &open);
        came = open.listen(stop, grows);
    }
    match came {
        Ok((body, _)) => {
            let rests = body["calls"].as_array().is_none_or(Vec::is_empty);
            let put_back = put_back(id, open);
            if rests {
                end_after_a_rest(id.to_string(), put_back, RESTS);
            }
            Ok(Reply { status: 200, body: body.to_string() })
        }
        // (Only this job was stopped: the person said more, and it is told that next.
        // Stopped for good, it is ended by `end`.)
        Err(why) if stop.stopped() => {
            put_back(id, open);
            Err(why)
        }
        Err(why) => {
            forget(id);
            Err(why)
        }
    }
}

/// Wait for one call the program does itself: up to its question, or to what
/// came back.
pub fn call(id: &str, call: &Call, run: &Run, stop: &Stop) -> Result<Done, String> {
    let Some(mut open) = take(id) else {
        return Ok(Done::failed("The program was ended before this answered. It may have run."));
    };
    open.settle(run);
    let came = open.wait_for(call, run, stop);
    if came.is_err() && !stop.stopped() {
        forget(id);
    } else {
        put_back(id, open);
    }
    came
}

/// Say to the one at work what the person said since its last answer: all of
/// it, oldest first; what it was told already is passed by.
pub fn say(id: &str, told: &[String]) {
    // (The lock is let go of before anything is written.)
    let pen = held(&OPEN).get(id).and_then(|slot| slot.pen.clone());
    if let Some(pen) = pen {
        pen.say_early(told);
    }
}

/// End one that nobody spoke to for a while. What it still has at work of its
/// own is waited for.
fn end_after_a_rest(id: String, put_back: u64, rests: Duration) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(rests);
            let mut all = held(&OPEN);
            let Some(open) = all.get_mut(&id).filter(|slot| slot.put_back == put_back).and_then(|slot| slot.open.as_mut()) else { return };
            if !open.has_something_at_work() {
                let ended = all.remove(&id);
                drop(all);
                drop(ended);
                return;
            }
        }
    });
}

/// End them all: when this program quits.
pub fn end_all() {
    let all = std::mem::take(&mut *held(&OPEN));
    drop(all);
}

/// What writes to a program that reads as it goes. The person's words come
/// from another thread than the job that is with it.
struct Pen {
    input: Mutex<ChildStdin>,
    said: Mutex<Said>,
}

#[derive(Default)]
struct Said {
    /// What it was told since its last answer.
    told: Vec<String>,
    /// How much was said of what its run could not take yet.
    early: usize,
    /// What each thing said is called, until the one who reads its answers knows it.
    ids: Vec<String>,
}

impl Pen {
    fn write(&self, line: &str) {
        let mut input = held(&self.input);
        // (It fails when the program has ended, which is seen where it is read.)
        let _ = input.write_all(line.as_bytes()).and_then(|()| input.write_all(b"\n")).and_then(|()| input.flush());
    }

    /// Gives what it is called.
    fn say(&self, words: &str) -> String {
        let id = new_id();
        held(&self.said).ids.push(id.clone());
        self.write(&wire::said_line(words, &id));
        id
    }

    fn say_early(&self, told: &[String]) {
        let new = {
            let mut said = held(&self.said);
            let new = told.get(said.early..).unwrap_or_default();
            said.told.extend(new.iter().cloned());
            said.early += new.len();
            new
        };
        new.iter().for_each(|words| drop(self.say(words)));
    }
}

/// A program at work in its session. Dropped, it is ended.
struct Open {
    name: String,
    child: Child,
    lines: Receiver<String>,
    errors: Arc<Mutex<String>>,
    /// Ends when nothing more can be written as an error.
    reads_errors: JoinHandle<Option<()>>,
    following: Following,
    desk: Arc<Desk>,
    /// The calls of its last answer, each its name and what it is given.
    calls: Vec<(String, Value)>,
    /// What it was started with: when that changes, so does the session.
    given: Given,
    folder: PathBuf,
    /// Its input, when it reads as it goes.
    pen: Option<Arc<Pen>>,
    /// It was started to go on with an earlier session.
    goes_on_with_another: bool,
    /// Its questions nobody answered yet, each with the step the person is
    /// asked on, once they are.
    questions: Vec<(wire::Question, Option<String>)>,
    /// What came back of calls nobody asked for yet.
    done: Vec<wire::Back>,
    /// The questions that were made a call of an answer.
    made_up: BTreeSet<String>,
    /// An answer that came while a call was waited for.
    early: Option<Value>,
    /// Lines it wrote while it rested, and the work of its own it has running.
    read_ahead: VecDeque<String>,
    at_work: BTreeSet<String>,
    /// It was told something and has not replied yet.
    is_busy: bool,
    /// It was started for this answer, and whether it ever gave one.
    is_new: bool,
    has_answered: bool,
}

/// The instructions, the tools and the line.
type Given = (Value, Value, String);

impl Open {
    fn given(endpoint: &Endpoint, body: &Value) -> Given {
        (body["instructions"].clone(), body["tools"].clone(), endpoint.program.as_ref().map(|program| program.session.clone()).unwrap_or_default())
    }

    /// `own`: it works with its own tools. `another`: it goes on with the session of this name.
    fn start(program: &Path, endpoint: &Endpoint, body: &Value, own: Option<&Own>, another: Option<&str>) -> Result<Open, String> {
        let name = endpoint.name.clone();
        let what = endpoint.program.as_ref().ok_or_else(|| format!("{name}: no program to start."))?;
        let failed = |why: String| format!("{name}: its session was not started: {why}.");
        let key = new_key().map_err(|problem| failed(problem.to_string()))?;
        let desk = Desk::open(&body["tools"], key.clone()).map_err(|problem| failed(problem.to_string()))?;
        let folder = std::env::temp_dir().join(format!("{FOLDER}{}", mark_of(&key)));
        std::fs::create_dir(&folder).map_err(|problem| failed(problem.to_string()))?;
        // (Beside the folder it starts in, so that is empty.)
        let (work, instructions) = (folder.join("work"), folder.join("instructions.md"));
        let made = std::fs::create_dir(&work).and_then(|()| std::fs::write(&instructions, body["instructions"].as_str().unwrap_or_default()));
        let talks = own.is_none() && wire::talks(endpoint);
        // (`name mark`: whatever that one left running when the app was closed is ended first, or two
        // would write one session.)
        let (another, left) = another.map_or((None, None), |another| another.split_once(' ').map_or((Some(another), None), |(name, mark)| (Some(name), Some(mark))));
        #[cfg(unix)]
        left.filter(|mark| mark.len() == MARK_LONG && mark.bytes().all(|byte| byte.is_ascii_hexdigit())).into_iter().for_each(end_marked);
        let (at, instructions) = (desk.address.clone(), instructions.to_string_lossy().into_owned());
        let given = |argument: String| wire::filled(&argument, &[("{address}", Some(&at)), ("{instructions}", Some(&instructions)), ("{id}", another), ("{model}", Some(endpoint.model.as_str()).filter(|model| !model.is_empty()))]);
        // (Such a program finds a session again only in the folder it was in.)
        let work = match own {
            Some(own) => own.folder.to_path_buf(),
            None if talks => shared_folder(&folder).map_err(failed)?,
            None => work,
        };
        let mut command = Command::new(program);
        command.args(split(&what.session).into_iter().filter_map(given)).current_dir(&work).env("DRY_TOOLS_KEY", &key).env(MARK, mark_of(&key));
        let there = std::env::vars_os().filter_map(|(name, _)| name.into_string().ok());
        what.left_out(there).iter().for_each(|variable| {
            command.env_remove(variable);
        });
        command.envs(what.variables());
        // What stands beside it may be what it is started by (`node`).
        if let Some(beside) = program.parent() {
            let path = std::env::var_os("PATH").unwrap_or_default();
            if let Ok(path) = std::env::join_paths(std::iter::once(beside.to_path_buf()).chain(std::env::split_paths(&path))) {
                command.env("PATH", path);
            }
        }
        // A group of its own, so ending it reaches everything it started.
        #[cfg(unix)]
        command.process_group(0);
        let started = made.and_then(|()| command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn());
        let mut child = started.map_err(|problem| {
            desk.close();
            let _ = std::fs::remove_dir_all(&folder);
            failed(problem.to_string())
        })?;
        let (input, output, errors_out) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let said = body["said"].as_str().unwrap_or_default().to_string();
        let pen = match (own.is_some() || talks, input) {
            (true, Some(input)) => {
                let pen = Pen { input: Mutex::new(input), said: Mutex::new(Said { told: since_the_answer(body), ..Said::default() }) };
                pen.say(&match another {
                    Some(_) if talks => begins_again_with(body),
                    Some(_) => goes_on_with(body),
                    None => said,
                });
                Some(Arc::new(pen))
            }
            (_, input) => {
                std::thread::spawn(move || input.map(|mut input| input.write_all(said.as_bytes())));
                None
            }
        };
        let (wrote, lines) = channel();
        std::thread::spawn(move || {
            let mut output = BufReader::new(output?);
            let mut line = Vec::new();
            // (Bytes, not text: a letter that is none becomes a mark, and ends nothing.)
            while output.read_until(b'\n', &mut line).ok()? > 0 {
                wrote.send(String::from_utf8_lossy(&line).into_owned()).ok()?;
                line.clear();
            }
            Some(())
        });
        let errors = Arc::new(Mutex::new(String::new()));
        let told = Arc::clone(&errors);
        let reads_errors = std::thread::spawn(move || {
            for line in BufReader::new(errors_out?).lines() {
                let mut told = held(&told);
                if told.len() < MOST_OF_ITS_ERRORS {
                    told.push_str(&line.ok()?);
                    told.push('\n');
                }
            }
            Some(())
        });
        let following = match own {
            Some(_) => Following::its_own(),
            None if talks => Following::talking(),
            None => Following::default(),
        };
        Ok(Open {
            name,
            child,
            lines,
            errors,
            reads_errors,
            following,
            desk,
            calls: Vec::new(),
            given: Open::given(endpoint, body),
            folder,
            pen,
            goes_on_with_another: another.is_some(),
            questions: Vec::new(),
            done: Vec::new(),
            made_up: BTreeSet::new(),
            early: None,
            read_ahead: VecDeque::new(),
            at_work: BTreeSet::new(),
            is_busy: true,
            is_new: true,
            has_answered: false,
        })
    }

    /// Hands over what its calls gave, and what was said since: words of the
    /// person's reach one that reads as it goes as theirs, which no text in a
    /// result can pass for.
    fn goes_on_with_results(&mut self, body: &Value) {
        self.calls.clear();
        self.is_busy = true;
        let Some(pen) = self.pen.clone() else { return self.desk.answer(body) };
        for words in since_the_answer(body) {
            let id = pen.say(&words);
            self.reads_until(&id);
        }
        let mut body = body.clone();
        body["more"] = json!([]);
        if let Some(told) = body["tells"].as_str().filter(|told| !told.is_empty()).map(str::to_string)
            && let Some(last) = body["results"].as_array_mut().and_then(|results| results.last_mut())
        {
            last["words"] = json!(format!("{}\n\n{told}", last["words"].as_str().unwrap_or_default()));
        }
        self.desk.answer(&body);
    }

    /// Waits until it says that it has this line, so that it is read with
    /// the result that comes after it.
    fn reads_until(&mut self, id: &str) {
        let since = Instant::now();
        while since.elapsed() < TO_HAVE_READ {
            match self.lines.recv_timeout(LOOK_EVERY) {
                Ok(line) => {
                    let is_it = line.contains(id);
                    self.read_ahead.push_back(line);
                    if is_it {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn is_told(&mut self, words: &str) {
        self.is_busy = true;
        if let Some(pen) = &self.pen {
            pen.say(words);
        }
    }

    /// Whether it can be told something new. What it is still at is ended
    /// first: nobody waits for that any more.
    fn is_at_rest(&mut self) -> bool {
        if self.is_over() {
            return false;
        }
        if !self.is_busy {
            return true;
        }
        let id = new_id();
        self.write(&wire::interrupt_line(&id));
        let (since, mut has_heard, mut has_ended) = (Instant::now(), false, false);
        while since.elapsed() < TO_LET_GO && !(has_heard && has_ended) {
            let line = match self.read_ahead.pop_front() {
                Some(line) => line,
                None => match self.lines.recv_timeout(LOOK_EVERY) {
                    Ok(line) => line,
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return false,
                },
            };
            let event: Value = serde_json::from_str(&line).unwrap_or_default();
            has_heard |= event["type"] == "control_response" && event["response"]["request_id"] == id.as_str();
            has_ended |= event["type"] == "result";
        }
        self.following.begins_anew();
        self.calls.clear();
        if let Some(pen) = &self.pen {
            held(&pen.said).ids.clear();
        }
        self.is_busy = !(has_heard && has_ended);
        !self.is_busy
    }

    /// It ended with nothing said of why, and not by itself.
    fn broke_off(&mut self) -> bool {
        // (A signal gives no code.)
        self.child.try_wait().ok().flatten().is_some_and(|status| status.code().is_none())
    }

    /// Whether the run has done just the calls this session waits for, and
    /// its instructions and tools are still those it was started with.
    fn waits_for(&self, body: &Value) -> bool {
        let done = body["results"].as_array().map(Vec::as_slice).unwrap_or_default();
        let same = done.len() == self.calls.len() && done.iter().zip(&self.calls).all(|(done, (name, with))| done["name"] == name.as_str() && &done["with"] == with);
        same && !done.is_empty() && (&self.given.0, &self.given.1) == (&body["instructions"], &body["tools"])
    }

    /// Follow it to its next calls or its reply: the answer, and whether it
    /// goes on after it.
    fn listen(&mut self, stop: &Stop, grows: &mut dyn FnMut(&Growing)) -> Result<(Value, bool), String> {
        let (since, mut first) = (Instant::now(), None);
        let mut came = self.listen_on(stop, &mut |so_far| {
            first.get_or_insert_with(|| since.elapsed());
            grows(so_far);
        })?;
        let milliseconds = |time: Duration| json!(time.as_millis() as u64);
        came.0["first"] = first.map_or(Value::Null, milliseconds);
        came.0["took"] = milliseconds(since.elapsed());
        if let Some(pen) = &self.pen {
            held(&pen.said).told.clear();
        }
        Ok(came)
    }

    fn listen_on(&mut self, stop: &Stop, grows: &mut dyn FnMut(&Growing)) -> Result<(Value, bool), String> {
        if let Some(early) = self.early.take() {
            return Ok((early, true));
        }
        loop {
            match self.next(stop)? {
                Came::Nothing | Came::Asks(_) | Came::AsksNoMore(_) | Came::Unknown(_) | Came::Did(_) => {}
                Came::Grew => grows(self.following.growing()),
                Came::Waits(limit) => grows(&Growing { waits: Some(limit), ..self.following.growing().clone() }),
                Came::Calls(body) => {
                    let calls = body["calls"].as_array().map(Vec::as_slice).unwrap_or_default();
                    // (Named as the server here names them.)
                    self.calls = calls.iter().map(|call| (call["name"].as_str().unwrap_or_default().replacen('.', "__", 1), call["with"].clone())).collect();
                    return Ok((body, true));
                }
                Came::Replied(body) => {
                    self.is_busy = false;
                    return Ok((self.with_its_questions(body), false));
                }
                Came::Failed(why) => return Err(format!("{} ended its session: {why}", self.name)),
            }
        }
    }

    /// What its next line says. What it asks and what it did is kept, and
    /// what nobody here knows is answered so.
    fn next(&mut self, stop: &Stop) -> Result<Came, String> {
        let line = loop {
            if stop.stopped() {
                return Err(format!("{}: its session was stopped.", self.name));
            }
            if let Some(line) = self.read_ahead.pop_front() {
                break line;
            }
            match self.lines.recv_timeout(LOOK_EVERY) {
                Ok(line) => {
                    self.sees_work(&line);
                    break line;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(self.ended()),
            }
        };
        if let Some(pen) = &self.pen {
            std::mem::take(&mut held(&pen.said).ids).iter().for_each(|id| self.following.was_told(id));
        }
        let came = self.following.line(&line);
        match &came {
            Came::Asks(question) => self.questions.push((question.clone(), None)),
            Came::AsksNoMore(id) => self.questions.retain(|(question, _)| question.id != *id),
            Came::Unknown(id) => self.write(&wire::unknown_line(id)),
            Came::Did(back) => self.done.extend(back.iter().cloned()),
            _ => {}
        }
        Ok(came)
    }

    fn write(&self, line: &str) {
        if let Some(pen) = &self.pen {
            pen.write(line);
        }
    }

    /// A reply while a helper of its own still asks something: the question
    /// is a call of the answer, so the person is asked.
    fn with_its_questions(&mut self, mut body: Value) -> Value {
        self.made_up.extend(self.questions.iter().map(|(question, _)| question.id.clone()));
        let calls: Vec<Value> = self.questions.iter().map(|(question, _)| json!({ "id": question.id, "name": question.name, "with": question.with })).collect();
        body["calls"] = json!(calls);
        body
    }

    /// Hand over what the run did since, and say no where the person did.
    fn settle(&mut self, run: &Run) {
        self.desk.answer(&json!({ "results": wire::done_since_the_answer(run) }));
        let refused = |id: &String| run.turns.iter().find_map(|turn| match turn {
            Turn::Tool(step) if step.call.id == *id && step.allowed == Some(false) => Some(step.came_back.clone().unwrap_or_default()),
            _ => None,
        });
        let (mut still, mut lines) = (Vec::new(), Vec::new());
        for (question, asked_on) in std::mem::take(&mut self.questions) {
            match asked_on.as_ref().and_then(refused) {
                Some(why) => lines.push(wire::answer_line(&question, Some(&why))),
                None => still.push((question, asked_on)),
            }
        }
        self.questions = still;
        lines.iter().for_each(|line| self.write(line));
    }

    /// Say what the person said since, but for what it was told already.
    fn say_more(&self, body: &Value) {
        let Some(pen) = &self.pen else { return };
        let since = since_the_answer(body);
        let mut told = std::mem::replace(&mut held(&pen.said).told, since.clone());
        held(&pen.said).early = 0;
        for words in &since {
            match told.iter().position(|one| one == words) {
                Some(at) => drop(told.remove(at)),
                None => drop(pen.say(words)),
            }
        }
    }

    /// Up to its question about this call, or to what came back of it.
    fn wait_for(&mut self, call: &Call, run: &Run, stop: &Stop) -> Result<Done, String> {
        let is_step = |id: &str| run.turns.iter().any(|turn| matches!(turn, Turn::Tool(step) if step.call.id == id));
        // The person said yes to the question they were shown.
        let is_allowed = run.waiting().is_some_and(|step| step.call.id == call.id && step.allowed == Some(true));
        let shown = run.asking.as_ref().filter(|asking| is_allowed && asking.shown.id == call.id).map(|asking| asking.mark.clone());
        if let Some(at) = self.questions.iter().position(|(question, _)| Some(&question.id) == shown.as_ref()) {
            let (question, _) = self.questions.remove(at);
            self.write(&wire::answer_line(&question, None));
            // (One that is only a question of a helper's has nothing to come back.)
            if question.id == call.id {
                return Ok(Done { heard: Heard::CameBack { words: "Allowed.".to_string(), failed: false }, wrote: None });
            }
        }
        loop {
            if let Some(at) = self.done.iter().position(|back| back.call == call.id) {
                let back = self.done.remove(at);
                return Ok(Done { heard: Heard::CameBack { words: cut_to_most(back.words), failed: back.failed }, wrote: back.wrote });
            }
            // About this call, or about one a helper of its own makes.
            if let Some((question, asked_on)) = self.questions.iter_mut().find(|(question, _)| question.call == call.id || question.id == call.id || !is_step(&question.call)) {
                *asked_on = Some(call.id.clone());
                let shown = Call { id: question.id.clone(), name: question.name.clone(), with: question.with.clone() };
                return Ok(Done { heard: Heard::Asks(Box::new(shown)), wrote: None });
            }
            // (Gone on without it.)
            if self.early.is_some() || self.made_up.contains(&call.id) {
                return Ok(Done::failed("The program went on without an answer to this."));
            }
            match self.next(stop)? {
                Came::Calls(body) => self.early = Some(body),
                Came::Replied(body) => self.early = Some(self.with_its_questions(body)),
                Came::Failed(why) => return Err(format!("{} ended its session: {why}", self.name)),
                _ => {}
            }
        }
    }

    fn is_over(&mut self) -> bool {
        self.child.try_wait().map_or(true, |ended| ended.is_some())
    }

    /// Whether it does something of its own while it rests.
    fn has_something_at_work(&mut self) -> bool {
        while let Ok(line) = self.lines.try_recv() {
            self.sees_work(&line);
            self.read_ahead.push_back(line);
        }
        !self.at_work.is_empty() && !self.is_over()
    }

    fn sees_work(&mut self, line: &str) {
        if self.pen.is_none() || !line.contains("\"task_") {
            return;
        }
        let event: Value = serde_json::from_str(line).unwrap_or_default();
        let id = event["task_id"].as_str().unwrap_or_default().to_string();
        match event["subtype"].as_str() {
            Some("task_started") => drop(self.at_work.insert(id)),
            Some("task_notification") => drop(self.at_work.remove(&id)),
            _ => {}
        }
    }

    /// It ended, and never said it had replied.
    fn ended(&mut self) -> String {
        let how = self.child.wait().ok().and_then(|status| status.code()).map_or("a signal".to_string(), |code| format!("exit {code}"));
        let since = Instant::now();
        while !self.reads_errors.is_finished() && since.elapsed() < ERRORS_COME_IN {
            std::thread::sleep(LOOK_EVERY);
        }
        let errors = held(&self.errors);
        let mut said: String = errors.trim().chars().take(MOST_OF_ITS_ERRORS).collect();
        if said.contains("unknown option") {
            said.push_str(" This version of it is not understood here.");
        }
        format!("{} ended its session with {how}: {}", self.name, if said.is_empty() { "it wrote no reason." } else { &said })
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.desk.close();
        // (The group is killed while the program is not waited for yet, so
        // its number is still its own. `--`: what follows is no flag; a
        // negative number names a group.)
        #[cfg(unix)]
        let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", self.child.id())]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = self.child.kill();
        // What left the group.
        #[cfg(unix)]
        end_marked(&mark_of(&self.desk.key));
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// What the person said since the last answer.
fn since_the_answer(body: &Value) -> Vec<String> {
    body["more"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

/// What one that goes on with an earlier session is told: the person's new
/// words, after a word on what was cut off, when something was.
fn goes_on_with(body: &Value) -> String {
    let more = body["more"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let was_cut_off = body["results"].as_array().is_some_and(|results| !results.is_empty());
    let told: Vec<&str> = was_cut_off.then_some(GO_ON.trim()).into_iter().chain(more).collect();
    if told.is_empty() { GO_ON.trim().to_string() } else { told.join("\n\n") }
}

/// The same for one that has our tools alone: beside that, what came of the
/// calls it never read, and what the app has to say.
fn begins_again_with(body: &Value) -> String {
    let results = body["results"].as_array().map(Vec::as_slice).unwrap_or_default();
    let gave = results.iter().map(|result| format!("{} gave: {}", result["name"].as_str().unwrap_or_default(), result["words"].as_str().unwrap_or_default()));
    let was_cut_off = body["was_cut_off"] == true || !results.is_empty();
    let news = news(body);
    let told: Vec<String> = was_cut_off.then(|| GO_ON.trim().to_string()).into_iter().chain(gave).chain(Some(news).filter(|news| !news.is_empty())).collect();
    if told.is_empty() { GO_ON.trim().to_string() } else { told.join("\n\n") }
}

/// The empty folder in which every session with our tools alone is started:
/// always the same, and only this person's. `mine` is one that was just made.
#[cfg(unix)]
fn shared_folder(mine: &Path) -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    let failed = |problem: std::io::Error| problem.to_string();
    let me = std::fs::symlink_metadata(mine).map_err(failed)?.uid();
    let folder = std::env::temp_dir().join(format!("dry-sessions-{me}"));
    // (No recursion: it fails when something is there, which is looked at next.)
    let _ = std::fs::DirBuilder::new().mode(0o700).create(&folder);
    let there = std::fs::symlink_metadata(&folder).map_err(failed)?;
    let is_mine = there.is_dir() && there.uid() == me && there.mode() & 0o022 == 0;
    let is_empty = std::fs::read_dir(&folder).map_err(failed)?.next().is_none();
    if is_mine && is_empty { Ok(folder) } else { Err(format!("{} has to be an empty folder that only you can write in", folder.display())) }
}
#[cfg(not(unix))]
fn shared_folder(mine: &Path) -> Result<PathBuf, String> {
    Ok(mine.join("work"))
}

/// What a session's programs are marked with: of its key, and not the key.
fn mark_of(key: &str) -> String {
    key.chars().rev().take(MARK_LONG).collect()
}
const MARK_LONG: usize = 16;

/// Ends all that carries this mark: twice, as one may have started another
/// meanwhile.
#[cfg(unix)]
fn end_marked(mark: &str) {
    for _ in 0..2 {
        let left = marked(mark);
        if left.is_empty() {
            break;
        }
        // (Each with its group, where it has one.)
        let groups: Vec<String> = left.iter().map(|one| format!("-{one}")).collect();
        let _ = Command::new("kill").arg("-KILL").arg("--").args(left).args(groups).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

/// The programs that carry this mark, by their numbers.
#[cfg(all(unix, not(target_os = "linux")))]
fn marked(mark: &str) -> Vec<String> {
    let Ok(all) = Command::new("ps").args(["-axEww", "-o", "pid=,command="]).stderr(Stdio::null()).output() else { return Vec::new() };
    let wanted = [format!("{MARK}={mark}"), format!("{FOLDER}{mark}")];
    let all = String::from_utf8_lossy(&all.stdout).into_owned();
    all.lines().filter(|line| wanted.iter().any(|wanted| line.contains(wanted))).filter_map(|line| line.split_whitespace().next()).map(str::to_string).collect()
}
#[cfg(target_os = "linux")]
fn marked(mark: &str) -> Vec<String> {
    let wanted = format!("{MARK}={mark}");
    let is_marked = |process: &str| std::fs::read(format!("/proc/{process}/environ")).is_ok_and(|all| all.split(|byte| *byte == 0).any(|one| one == wanted.as_bytes()));
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(|one| one.file_name().into_string().ok());
    all.filter(|name| name.bytes().all(|byte| byte.is_ascii_digit())).filter(|name| is_marked(name)).collect()
}

/// A new name, in the form such programs give theirs.
fn new_id() -> String {
    let key = new_key().unwrap_or_default();
    let part = |from: usize, to: usize| key.get(from..to).unwrap_or_default().to_string();
    format!("{}-{}-4{}-8{}-{}", part(0, 8), part(8, 12), part(12, 15), part(15, 18), part(18, 30))
}

/// A key nobody can guess, from the system.
fn new_key() -> std::io::Result<String> {
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The server a session finds the engine's tools at.
struct Desk {
    address: String,
    key: String,
    server: Server,
    now: Mutex<Now>,
    /// Told when something came back, or the desk closed.
    came: Condvar,
}

#[derive(Default)]
struct Now {
    /// What came back and was not handed over yet, as the request has it.
    back: Vec<Value>,
    closed: bool,
}

impl Desk {
    fn open(tools: &Value, key: String) -> std::io::Result<Arc<Desk>> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = format!("http://{}/mcp", listener.local_addr()?);
        let tools: Vec<Tool> = serde_json::from_value(tools.clone()).unwrap_or_default();
        let server = Server { name: SERVER.into(), version: env!("CARGO_PKG_VERSION").into(), instructions: String::new(), tools };
        let desk = Arc::new(Desk { address, key, server, now: Mutex::default(), came: Condvar::new() });
        let at_it = Arc::clone(&desk);
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                if held(&at_it.now).closed {
                    return;
                }
                let desk = Arc::clone(&at_it);
                if let Ok(connection) = connection {
                    std::thread::spawn(move || desk.serve(connection));
                }
            }
        });
        Ok(desk)
    }

    /// The results of the run's calls, and what the person said after them,
    /// which goes with the last.
    fn answer(&self, body: &Value) {
        let mut results = body["results"].as_array().cloned().unwrap_or_default();
        let more: Vec<&str> = body["more"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if let Some(last) = results.last_mut().filter(|_| !more.is_empty()) {
            last["words"] = json!(format!("{}\n\nThe person says now: {}", last["words"].as_str().unwrap_or_default(), more.join("\n\n")));
        }
        held(&self.now).back = results;
        self.came.notify_all();
    }

    fn close(&self) {
        held(&self.now).closed = true;
        self.came.notify_all();
        // The listening thread is woken once more, to see that it is over.
        if let Some(at) = self.address.strip_prefix("http://").and_then(|rest| rest.strip_suffix("/mcp")) {
            let _ = TcpStream::connect(at);
        }
    }

    /// One connection, one request.
    fn serve(&self, connection: TcpStream) -> Option<()> {
        connection.set_read_timeout(Some(Duration::from_secs(30))).ok()?;
        let mut writer = connection.try_clone().ok()?;
        let asked = read_request(BufReader::new(connection))?;
        let mut say = |status: &str, body: &str| write!(writer, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).ok();
        if asked.key.as_deref() != Some(&format!("Bearer {}", self.key)) {
            return say("401 Unauthorized", "");
        }
        if asked.method != "POST" {
            return say("405 Method Not Allowed", "");
        }
        if let Ok(Message::Request { id, method, params }) = Message::read(&asked.body)
            && method == "tools/call"
            && self.server.tools.iter().any(|tool| params["name"] == tool.name.as_str())
        {
            write!(writer, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n: it is being done\n\n").ok()?;
            let back = self.wait_for(&params, &mut writer)?;
            let words = Part::Text(back["words"].as_str().unwrap_or_default().to_string());
            let picture = back["picture"].as_str().and_then(|picture| picture.strip_prefix("data:")?.split_once(";base64,"));
            let picture = picture.map(|(kind, data)| Part::Other(json!({ "type": "image", "mimeType": kind, "data": data })));
            let outcome = Outcome { content: std::iter::once(words).chain(picture).collect(), failed: back["failed"] == true };
            return write!(writer, "event: message\ndata: {}\n\n", Message::result(&id, outcome.to_json())).ok();
        }
        match self.server.hear(&asked.body, &mut |name, _| Outcome { content: vec![Part::Text(format!("{name}: not here."))], failed: true }) {
            Some(answer) => say("200 OK", &answer),
            None => say("202 Accepted", ""),
        }
    }

    /// What came back of one call, once the run did it. `None`: nobody waits
    /// any more.
    fn wait_for(&self, params: &Value, writer: &mut TcpStream) -> Option<Value> {
        let none = json!({});
        let with = if params["arguments"].is_null() { &none } else { &params["arguments"] };
        let its_id = &params["_meta"]["claudecode/toolUseId"];
        let mut now = held(&self.now);
        loop {
            if now.closed {
                return None;
            }
            // By its own number where the program sends it, else the first alike.
            let by_id = now.back.iter().position(|back| its_id.is_string() && &back["id"] == its_id);
            let found = by_id.or_else(|| now.back.iter().position(|back| back["name"] == params["name"] && &back["with"] == with));
            if let Some(at) = found {
                return Some(now.back.remove(at));
            }
            let (again, waited) = self.came.wait_timeout(now, SIGN_OF_LIFE).unwrap_or_else(PoisonError::into_inner);
            now = again;
            if waited.timed_out() {
                write!(writer, ": it is being done\n\n").ok()?;
            }
        }
    }
}

/// A request as far as it matters here.
struct Asked {
    method: String,
    key: Option<String>,
    body: String,
}

/// Read one HTTP request; `None` when it is not whole, or too long.
fn read_request(mut from: impl BufRead) -> Option<Asked> {
    let mut head = Vec::new();
    loop {
        let mut line = String::new();
        from.by_ref().take(MOST_HEAD).read_line(&mut line).ok().filter(|size| *size > 0)?;
        let line = line.trim_end().to_string();
        if line.is_empty() {
            break;
        }
        head.push(line);
        if head.len() > 100 {
            return None;
        }
    }
    let field = |name: &str| head.iter().skip(1).filter_map(|line| line.split_once(':')).find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.trim().to_string());
    let length: usize = field("content-length").map_or(Some(0), |length| length.parse().ok())?;
    if length > MOST_ASKED {
        return None;
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body).ok()?;
    Some(Asked { method: head.first()?.split(' ').next()?.to_string(), key: field("authorization"), body: String::from_utf8(body).ok()? })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use dry_core::engine::{Agent, Want};
    use std::os::unix::fs::PermissionsExt;

    /// A program that plays a session: it asks for the tool `read` through
    /// the server it is given, as the real ones do, and says what it got.
    const PLAYS: &str = r#"#!/bin/sh
said=$(cat)
address=$1
event() { printf '{"type":"stream_event","event":%s}\n' "$1"; }
ask() { curl -sN -H "Authorization: Bearer $DRY_TOOLS_KEY" -d "$1" "$address"; }
[ -z "$(curl -s -d '{}' "$address")" ] || exit 9
ask '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | grep -q '"name":"read"' || exit 8
event '{"type":"message_start","message":{"usage":{"input_tokens":10,"output_tokens":1}}}'
event '{"type":"content_block_start","content_block":{"type":"text","text":""}}'
event '{"type":"content_block_delta","delta":{"type":"text_delta","text":"I look."}}'
event '{"type":"content_block_start","content_block":{"type":"tool_use","id":"t1","name":"mcp__dry__read","input":{}}}'
event '{"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{\"path\":\"a.txt\"}"}}'
event '{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":5}}'
event '{"type":"message_stop"}'
got=$(ask '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read","arguments":{"path":"a.txt"}}}' | sed -n 's/.*"text":"\([^"]*\)".*/\1/p')
event '{"type":"message_start","message":{"usage":{"input_tokens":20,"output_tokens":1}}}'
event '{"type":"content_block_start","content_block":{"type":"text","text":""}}'
event "{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"$said It says $got, told $(cat "$2").\"}}"
event '{"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":7}}'
event '{"type":"message_stop"}'
echo '{"type":"result","is_error":false}'
"#;

    struct Player(PathBuf);

    impl Player {
        fn new(test: &str, script: &str) -> Player {
            let folder = std::env::temp_dir().join(format!("dry-session-test-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let file = folder.join("plays");
            std::fs::write(&file, script).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            Player(file)
        }
    }

    impl Drop for Player {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    fn process_of(id: &str) -> u32 {
        held(&OPEN)[id].open.as_ref().unwrap().child.id()
    }

    fn agent() -> Agent {
        let endpoint = Endpoint::read("plays", "Plays.\n\n## endpoint\n- api: command\n- program: plays\n- session: {address} {instructions}\n").unwrap();
        let engine = dry_core::engine::Engine::read("helper", "Helps.\n\n## tools\n- read\n\n## instructions\nBe brief\n").unwrap();
        let read = dry_core::engine::Card::of_text("read", "Reads.", &[dry_core::engine::Takes { name: "path", about: "It", required: true }]);
        Agent::new(engine, &[read], dry_core::engine::wire::session::of(&endpoint).unwrap()).unwrap()
    }

    fn asked(agent: &Agent, run: &Run) -> Request {
        match agent.want(run) {
            Want::Model(request) => request,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_run_goes_on_inside_a_session_and_does_its_calls_itself() {
        let (player, agent, id) = (Player::new("whole", PLAYS), agent(), "session-whole");
        let run = agent.hear(&Run::new("helper"), Heard::Said("What is in it?".into())).unwrap();
        let mut seen = Vec::new();
        let reply = ask(id, &player.0, &agent.endpoint, &asked(&agent, &run), &Stop::new(), &mut |so_far| seen.push(so_far.words.clone())).unwrap();
        assert_eq!(seen[0], "I look.");
        let run = agent.hear(&run, Heard::Replied { status: reply.status, body: reply.body }).unwrap();
        assert_eq!(agent.want(&run), Want::Tool(Call { id: "t1".into(), name: "read".into(), with: json!({ "path": "a.txt" }) }));
        let run = agent.hear(&run, Heard::CameBack { words: "hello".into(), failed: false }).unwrap();
        let process = process_of(id);
        let reply = ask(id, &player.0, &agent.endpoint, &asked(&agent, &run), &Stop::new(), &mut |_| {}).unwrap();
        let run = agent.hear(&run, Heard::Replied { status: reply.status, body: reply.body }).unwrap();
        assert_eq!(run.reply(), Some("What is in it? It says hello, told Be brief."), "one session from the first word to the last");
        assert_eq!(agent.want(&run), Want::Nothing);
        assert!(!end(id), "it is over");
        assert!(!Command::new("kill").args(["-0", &process.to_string()]).stderr(Stdio::null()).status().unwrap().success());
    }

    #[test]
    fn one_that_waits_for_other_calls_is_ended_and_another_is_told_all() {
        let (player, agent, id) = (Player::new("again", PLAYS), agent(), "session-again");
        let run = agent.hear(&Run::new("helper"), Heard::Said("What is in it?".into())).unwrap();
        ask(id, &player.0, &agent.endpoint, &asked(&agent, &run), &Stop::new(), &mut |_| {}).unwrap();
        let first = process_of(id);
        ask(id, &player.0, &agent.endpoint, &asked(&agent, &run), &Stop::new(), &mut |_| {}).unwrap();
        assert_ne!(process_of(id), first);
        assert!(end(id) && !end(id));
    }

    #[test]
    fn a_stop_or_an_end_without_a_reply_is_a_sentence() {
        let agent = agent();
        let run = agent.hear(&Run::new("helper"), Heard::Said("Go".into())).unwrap();
        let of = |player: &Player, stop: &Stop| ask("session-ends", &player.0, &agent.endpoint, &asked(&agent, &run), stop, &mut |_| {}).unwrap_err();
        assert_eq!(of(&Player::new("dies", "#!/bin/sh\necho not signed in >&2; exit 3\n"), &Stop::new()), "plays ended its session with exit 3: not signed in");
        // (What it wrote may come after it has ended.)
        let late = "#!/bin/sh\n(sleep 0.3; echo not signed in >&2) >&- &\nexit 3\n";
        assert_eq!(of(&Player::new("late", late), &Stop::new()), "plays ended its session with exit 3: not signed in");
        let stop = Stop::new();
        stop.stop();
        assert_eq!(of(&Player::new("stops", "#!/bin/sh\nsleep 30\n"), &stop), "plays: its session was stopped.");
    }

    /// A program that works with its own tools: it asks before a command,
    /// leaves something running, reads what is said meanwhile, and goes on
    /// with an earlier session by its name.
    const ITS_OWN: &str = r#"#!/bin/sh
out() { printf '%s\n' "$1"; }
event() { out "{\"type\":\"stream_event\",\"session_id\":\"s1\",\"event\":$1}"; }
hear() { while read -r line; do case $line in *"$1"*) return;; esac; done; exit; }
field() { printf '%s' "$line" | sed "s/.*\"$1\":\"\([^\"]*\)\".*/\1/"; }
calls() {
  event '{"type":"message_start","message":{"usage":{"input_tokens":1,"output_tokens":1}}}'
  event "{\"type\":\"content_block_start\",\"content_block\":{\"type\":\"tool_use\",\"id\":\"$1\",\"name\":\"Bash\",\"input\":{}}}"
  event "{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"input_json_delta\",\"partial_json\":\"{\\\"command\\\":\\\"$2\\\"}\"}}"
  out "{\"type\":\"control_request\",\"request_id\":\"r-$1\",\"request\":{\"subtype\":\"can_use_tool\",\"tool_name\":\"Bash\",\"input\":{\"command\":\"$2\"},\"tool_use_id\":\"$1\"}}"
  event '{"type":"message_stop"}'
}
back() { out "{\"type\":\"user\",\"parent_tool_use_id\":null,\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"$1\",\"content\":\"$2\",\"is_error\":$3}]},\"tool_use_result\":{\"filePath\":\"$PWD/a.txt\",\"originalFile\":\"old\"}}"; }
read_it() { out "{\"type\":\"command_lifecycle\",\"command_uuid\":\"$(field uuid)\",\"state\":\"started\"}"; }
replies() {
  event '{"type":"message_start","message":{"usage":{"input_tokens":1,"output_tokens":1}}}'
  event '{"type":"content_block_start","content_block":{"type":"text","text":""}}'
  event "{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"$1\"}}"
  event '{"type":"message_stop"}'
  out '{"type":"result","session_id":"s1","is_error":false}'
}
case $* in *gone*) echo 'no such session' >&2; exit 1;; esac
hear '"type":"user"'
out '{"type":"system","subtype":"init","session_id":"s1"}'
read_it
case $* in *s1*) replies "Went on with $2: $(field content)"; hear never;; esac
[ "$(field content)" = "Short" ] && { replies "In $(basename "$PWD"), $1."; hear never; }
calls t1 'make it'
hear control_response
case $line in *'"behavior":"allow"'*) ;; *) exit 7;; esac
perl -e 'setpgrp(0,0); exec "sleep", "77"' > /dev/null 2>&1 &
echo $! > left.pid
hear 'In the middle'
told=$(field content)
replies 'Too early.'
read_it
back t1 made false
calls t2 'throw it away'
hear control_response
back t2 "$(field message)" true
replies "Told: $told. No: $(field message)"
hear never
"#;

    fn its_own() -> (Agent, Card) {
        let file = "Mine.\n\n## endpoint\n- api: command\n- program: mine\n- own: --mode={mode} --resume={id}\n- modes: ask, plan\n";
        let endpoint = wire::of_its_own(&Endpoint::read("mine", file).unwrap(), None, None).unwrap();
        let engine = dry_core::engine::Engine::read("coder", "Works.\n\n## tools\n- its-own\n- read\n\n## instructions\nWork.\n").unwrap();
        let read = Card::of_text("read", "Reads.", &[]);
        (Agent::new(engine, std::slice::from_ref(&read), endpoint).unwrap(), read)
    }
    use dry_core::engine::Card;

    /// One step of a run as a host does it: what the run waits for, done.
    fn does(id: &str, player: &Player, folder: &Path, agent: &Agent, run: &Run) -> Run {
        let heard = match agent.want(run) {
            Want::Model(request) => {
                let own = Own { folder, run };
                let reply = ask_its_own(id, &player.0, &agent.endpoint, &request, &own, &Stop::new(), &mut |_| {}).unwrap();
                Heard::Replied { status: reply.status, body: reply.body }
            }
            Want::Tool(tool) => call(id, &tool, run, &Stop::new()).unwrap().heard,
            other => panic!("{other:?}"),
        };
        agent.hear(run, heard).unwrap()
    }

    fn is_alive(process: &str) -> bool {
        Command::new("kill").args(["-0", process]).stderr(Stdio::null()).status().unwrap().success()
    }

    #[test]
    fn with_its_own_tools_its_questions_reach_the_person_and_words_in_the_middle_reach_it() {
        let (player, (agent, _), id) = (Player::new("own", ITS_OWN), its_own(), "session-own");
        let folder = player.0.parent().unwrap().join("place");
        std::fs::create_dir(&folder).unwrap();
        let run = agent.hear(&Run::new("coder"), Heard::Said("Go".into())).unwrap();
        let run = does(id, &player, &folder, &agent, &run);
        // Its question is the person's, to the letter.
        let run = does(id, &player, &folder, &agent, &run);
        let shown = Call { id: "t1".into(), name: "Bash".into(), with: json!({ "command": "make it" }) };
        assert_eq!(agent.want(&run), Want::Person(shown.clone()));
        let run = agent.hear(&run, Heard::Allowed(true)).unwrap();
        assert_eq!(agent.want(&run), Want::Tool(shown.clone()));
        // Said while the call is being done: it is told at once, and once.
        let told = ["In the middle".to_string()];
        let speaks = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            say(id, &told);
            say(id, &told);
        });
        let done = call(id, &shown, &run, &Stop::new()).unwrap();
        speaks.join().unwrap();
        assert_eq!(done, Done { heard: Heard::CameBack { words: "made".into(), failed: false }, wrote: Some((format!("{}/a.txt", std::fs::canonicalize(&folder).unwrap().display()), Some("old".into()))) });
        let run = agent.hear(&run, done.heard).unwrap();
        let run = agent.hear(&run, Heard::Said("In the middle".into())).unwrap();
        let run = does(id, &player, &folder, &agent, &run);
        // What it had replied before it read the words is kept, and was not the end.
        assert!(matches!(run.turns.iter().rev().nth(1), Some(Turn::Model(answer)) if answer.words == "Too early." && answer.calls.len() == 1), "{:?}", run.turns);
        let run = does(id, &player, &folder, &agent, &run);
        let run = agent.hear(&run, Heard::Allowed(false)).unwrap();
        let run = does(id, &player, &folder, &agent, &run);
        assert_eq!(run.reply(), Some("Told: In the middle. No: The person said no to this call."));

        // It rests, and a stop ends it with what left its group.
        let left = std::fs::read_to_string(folder.join("left.pid")).unwrap().trim().to_string();
        let process = process_of(id).to_string();
        assert!(is_alive(&process) && is_alive(&left));
        assert!(end(id));
        std::thread::sleep(Duration::from_millis(100));
        assert!(!is_alive(&process) && !is_alive(&left), "what it started is gone too");

        // The next words go on with the same session.
        let run = agent.hear(&run, Heard::Said("And now?".into())).unwrap();
        let run = does(id, &player, &folder, &agent, &run);
        assert_eq!(run.reply(), Some("Went on with --resume=s1: And now?"));
        end(id);
    }

    #[test]
    fn one_whose_earlier_session_is_gone_is_told_everything_and_a_call_nobody_does_any_more_is_closed() {
        let (player, (agent, _), id) = (Player::new("gone", ITS_OWN), its_own(), "session-gone");
        let folder = player.0.parent().unwrap().to_path_buf();
        let before = json!({ "words": "Yes?", "thought": "", "calls": [], "session": "gone" }).to_string();
        let run = agent.hear(&Run::new("coder"), Heard::Said("Hello".into())).unwrap();
        let run = agent.hear(&run, Heard::Replied { status: 200, body: before }).unwrap();
        let run = agent.hear(&run, Heard::Said("Go on".into())).unwrap();
        let run = does(id, &player, &folder, &agent, &run);
        assert!(matches!(agent.want(&run), Want::Tool(_)), "a new one was started, and works");
        assert!(end(id));
        let Want::Tool(tool) = agent.want(&run) else { panic!() };
        let Heard::CameBack { words, failed: true } = call(id, &tool, &run, &Stop::new()).unwrap().heard else { panic!() };
        assert!(words.contains("It may have run"), "{words}");
    }

    #[test]
    fn a_job_that_is_stopped_leaves_it_open_and_one_that_rests_long_is_ended() {
        let (player, (agent, _), id) = (Player::new("rests", ITS_OWN), its_own(), "session-rests");
        let folder = player.0.parent().unwrap().to_path_buf();
        let run = agent.hear(&Run::new("coder"), Heard::Said("Short".into())).unwrap();
        let stop = Stop::new();
        stop.stop();
        let own = Own { folder: &folder, run: &run };
        assert!(ask_its_own(id, &player.0, &agent.endpoint, &asked(&agent, &run), &own, &stop, &mut |_| {}).is_err());
        let process = process_of(id);
        let run = does(id, &player, &folder, &agent, &run);
        assert_eq!(process_of(id), process, "the same goes on, and was told once");
        assert!(run.reply().unwrap().ends_with("--mode=ask."), "{:?}", run.reply());
        let put_back = held(&OPEN)[id].put_back;
        end_after_a_rest(id.to_string(), put_back - 1, Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(200));
        assert!(held(&OPEN).contains_key(id), "it was spoken to since");
        end_after_a_rest(id.to_string(), put_back, Duration::from_millis(1));
        let is_ended = || !held(&OPEN).contains_key(id) && !is_alive(&process.to_string());
        assert!((0..500).any(|_| {
            std::thread::sleep(Duration::from_millis(20));
            is_ended()
        }));
    }

    // ── One that reads as it goes, with our tools alone ──────────────────

    /// Does what its file `steps` says, as the real one does it.
    const STAND_IN: &str = include_str!("stand_in/session.sh");

    struct Talks {
        player: Player,
        endpoint: Endpoint,
        id: String,
    }

    impl Talks {
        fn new(test: &str, steps: &[&str]) -> Talks {
            let player = Player::new(test, STAND_IN);
            let line = "-p --input-format stream-json --model={model} --resume={id} --address={address} --instructions={instructions}";
            let endpoint = Endpoint::read("plays", &format!("Plays.\n\n## endpoint\n- api: command\n- program: plays\n- model: stand-in-1\n- session: {line}\n- without: STAND_IN_K*\n- with: STAND_IN_TAKES=1\n")).unwrap();
            let talks = Talks { player, endpoint, id: format!("talks-{test}") };
            std::fs::write(talks.file("steps"), steps.join("\n")).unwrap();
            talks
        }

        fn file(&self, name: &str) -> PathBuf {
            self.player.0.with_file_name(name)
        }

        fn heard(&self) -> String {
            std::fs::read_to_string(self.file("heard")).unwrap_or_default()
        }

        fn starts(&self) -> usize {
            self.heard().lines().filter(|line| line.starts_with("start ")).count()
        }

        fn process(&self) -> String {
            std::fs::read_to_string(self.file("pid")).unwrap().trim().to_string()
        }

        fn asks(&self, more: Value, stop: &Stop) -> Result<Value, String> {
            let tool = |name: &str| json!({ "name": name, "description": "", "inputSchema": { "type": "object" } });
            let mut body = json!({ "instructions": "Be brief.", "tools": [tool("files__write"), tool("one__look"), tool("two__look")], "said": "All of it.", "results": [], "more": [] });
            more.as_object().unwrap().iter().for_each(|(key, value)| body[key] = value.clone());
            let request = Request { path: String::new(), headers: Vec::new(), key: dry_core::engine::KeyAs::Bearer, body };
            ask(&self.id, &self.player.0, &self.endpoint, &request, stop, &mut |_| {}).map(|reply| serde_json::from_str(&reply.body).unwrap())
        }

        fn ask(&self, more: Value) -> Value {
            self.asks(more, &Stop::new()).unwrap()
        }
    }

    /// The results of an answer's calls, as a run gives them.
    fn gave(answer: &Value, words: &str) -> Value {
        let calls = answer["calls"].as_array().unwrap().iter();
        json!(calls.map(|call| json!({ "id": call["id"], "name": call["name"].as_str().unwrap().replace('.', "__"), "with": call["with"], "words": words, "failed": false })).collect::<Vec<Value>>())
    }

    #[test]
    fn it_stays_open_after_its_reply_and_is_told_only_what_is_new() {
        let talks = Talks::new("stays", &[r#"call files.write {"path":"a.txt"}"#, "words One.", "end", "words Two.", "end"]);
        let first = talks.ask(json!({}));
        assert_eq!((first["calls"][0]["name"].as_str(), &first["calls"][0]["with"], &first["is_new"]), (Some("files.write"), &json!({ "path": "a.txt" }), &json!(true)));
        assert_eq!((&first["read"], &first["cached"], &first["wrote"], &first["model"]), (&json!(2102), &json!(2000), &json!(40), &json!("stand-in-1")));
        assert!(first["first"].is_u64() && first["took"].as_u64() >= first["first"].as_u64());
        let second = talks.ask(json!({ "results": gave(&first, "wrote a.txt"), "tells": "From dry: a skill is open." }));
        assert_eq!((second["words"].as_str(), &second["is_new"], &second["window"], &second["limits"][0]["full"]), (Some("One."), &json!(false), &json!(200000), &json!(27)));
        let third = talks.ask(json!({ "more": ["And now?"], "said": "All of it, and more." }));
        assert_eq!(third["words"], "Two.");
        let heard = talks.heard();
        assert_eq!(talks.starts(), 1, "{heard}");
        assert!(heard.contains("instructions Be brief.") && heard.contains(r#""content":"All of it.""#) && heard.contains(r#""content":"And now?""#));
        assert!(heard.contains(r"wrote a.txt\n\nFrom dry: a skill is open."), "{heard}");
        assert!(heard.contains("--model=stand-in-1") && !heard.contains("--resume"), "{heard}");
        let process = talks.process();
        assert!(is_alive(&process) && end(&talks.id) && !is_alive(&process));
    }

    #[test]
    fn it_gets_the_variables_of_its_file_and_none_it_is_to_be_without_and_starts_where_nothing_is() {
        // (Set for this whole program: no other test reads it.)
        unsafe { std::env::set_var("STAND_IN_KEEPS", "seen") };
        let talks = Talks::new("variables", &["words Hello.", "end"]);
        talks.ask(json!({}));
        let start = talks.heard().lines().find(|line| line.starts_with("start ")).unwrap().to_string();
        assert!(start.contains("| none 1 ") && start.contains("/dry-sessions-"), "{start}");
        end(&talks.id);
    }

    #[test]
    fn two_calls_of_one_answer_are_both_open_and_each_gets_its_own_result() {
        let talks = Talks::new("both", &["both one.look {} two.look {}", "words Seen.", "end"]);
        let first = talks.ask(json!({}));
        let mut results = gave(&first, "");
        // Handed over in the other order.
        (results[0]["words"], results[1]["words"]) = (json!("of one"), json!("of two"));
        results.as_array_mut().unwrap().reverse();
        let mut back = results.clone();
        back.as_array_mut().unwrap().reverse();
        assert_eq!(talks.ask(json!({ "results": back }))["words"], "Seen.");
        let heard = talks.heard();
        assert!(heard.lines().any(|line| line.starts_with("gave 1 ") && line.contains("of one")) && heard.lines().any(|line| line.starts_with("gave 2 ") && line.contains("of two")), "{heard}");
        end(&talks.id);
    }

    #[test]
    fn a_picture_that_a_call_gave_goes_with_its_words() {
        let talks = Talks::new("picture", &["call one.look {}", "words Seen.", "end"]);
        let mut results = gave(&talks.ask(json!({})), "the page");
        results[0]["picture"] = json!("data:image/png;base64,AAAA");
        talks.ask(json!({ "results": results }));
        assert!(talks.heard().contains(r#""the page"},{"type":"image","mimeType":"image/png","data":"AAAA"}"#), "{}", talks.heard());
        end(&talks.id);
    }

    #[test]
    fn what_the_person_says_in_the_middle_is_a_line_of_theirs_and_comes_before_the_result() {
        let talks = Talks::new("middle", &["call one.look {}", "words Red then.", "end"]);
        let first = talks.ask(json!({}));
        let second = talks.ask(json!({ "results": gave(&first, "blue"), "more": ["Make it red."] }));
        assert_eq!(second["words"], "Red then.");
        let heard = talks.heard();
        let at = |what: &str| heard.lines().position(|line| line.contains(what)).unwrap_or_else(|| panic!("{what}: {heard}"));
        assert!(at(r#""content":"Make it red.""#) < at("gave "), "{heard}");
        assert!(!heard.lines().any(|line| line.starts_with("gave ") && line.contains("red")), "no result says it");
        end(&talks.id);
    }

    #[test]
    fn an_answer_that_is_let_go_of_is_ended_and_the_same_session_goes_on_with_what_is_said_now() {
        let talks = Talks::new("cut", &["call one.look {}", "sleep 60", "end", "words Now this.", "end"]);
        let first = talks.ask(json!({}));
        let stop = Stop::new();
        let button = stop.clone();
        let pressed = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            button.stop();
        });
        assert!(talks.asks(json!({ "results": gave(&first, "blue") }), &stop).unwrap_err().contains("was stopped"));
        pressed.join().unwrap();
        // (Its steps go on after the one it was cut off in.)
        std::fs::write(talks.file("at"), "3").unwrap();
        let process = talks.process();
        assert_eq!(talks.ask(json!({ "more": ["Stop that. Do this."] }))["words"], "Now this.");
        assert_eq!((talks.process(), talks.starts()), (process, 1));
        assert!(talks.heard().contains(r#""subtype":"interrupt""#));
        end(&talks.id);
    }

    #[test]
    fn a_stop_ends_it_in_the_middle_of_an_answer_with_all_it_began() {
        let talks = Talks::new("stopped", &["call one.look {}", "sleep 60"]);
        let first = talks.ask(json!({}));
        let (id, process) = (talks.id.clone(), talks.process());
        let stop = Stop::new();
        let button = stop.clone();
        let pressed = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            // As a run is stopped: its job, and its session.
            button.stop();
            end(&id);
        });
        assert!(talks.asks(json!({ "results": gave(&first, "blue") }), &stop).is_err());
        pressed.join().unwrap();
        assert!(!is_alive(&process) && !held(&OPEN).contains_key(&talks.id));
        // One that is stopped before its first answer is known to nobody: it is ended too.
        let unknown = Talks::new("unknown", &["sleep 60"]);
        let stop = Stop::new();
        let button = stop.clone();
        let file = unknown.file("pid");
        let pressed = std::thread::spawn(move || {
            while !file.exists() {
                std::thread::sleep(Duration::from_millis(20));
            }
            button.stop();
        });
        assert!(unknown.asks(json!({}), &stop).is_err());
        pressed.join().unwrap();
        assert!(!is_alive(&unknown.process()) && !held(&OPEN).contains_key(&unknown.id));
    }

    #[test]
    fn one_that_is_killed_goes_on_by_its_name_and_is_told_what_it_did_not_read() {
        let talks = Talks::new("killed", &["call one.look {}", "words Went on.", "end"]);
        let first = talks.ask(json!({}));
        let name = first["goes_on_as"].as_str().unwrap().to_string();
        let process = talks.process();
        Command::new("kill").args(["-KILL", &process]).status().unwrap();
        while is_alive(&process) && held(&OPEN)[&talks.id].open.as_ref().is_some_and(|_| Command::new("ps").args(["-o", "stat=", "-p", &process]).output().is_ok_and(|out| !out.stdout.starts_with(b"Z"))) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let second = talks.ask(json!({ "results": gave(&first, "a red door"), "goes_on_as": name }));
        assert_eq!((second["words"].as_str(), &second["is_new"]), (Some("Went on."), &json!(true)));
        let (heard, id) = (talks.heard(), name.split(' ').next().unwrap());
        assert!(heard.contains(&format!("--resume={id}")) && heard.contains(GO_ON.lines().next().unwrap()) && heard.contains("one__look gave: a red door"), "{heard}");
        assert_eq!(second["goes_on_as"].as_str().unwrap().split(' ').next(), Some(id), "the same one");
        end(&talks.id);
    }

    #[test]
    fn what_the_app_left_running_as_it_died_is_ended_before_the_same_session_goes_on() {
        let talks = Talks::new("left", &["call one.look {}", "words Went on.", "end"]);
        let first = talks.ask(json!({}));
        let process = talks.process();
        // As after a crash: nobody here knows it any more, and it runs.
        let slot = held(&OPEN).remove(&talks.id).unwrap();
        assert!(is_alive(&process));
        let second = talks.ask(json!({ "goes_on_as": first["goes_on_as"], "more": ["Go on."] }));
        assert_eq!(second["words"], "Went on.");
        let mut open = slot.open.unwrap();
        assert!(open.is_over(), "two would write one session");
        end(&talks.id);
    }

    #[test]
    fn one_whose_session_is_gone_is_begun_anew_and_told_all() {
        let talks = Talks::new("lost", &["words Hello.", "end"]);
        let came = talks.ask(json!({ "goes_on_as": "gone 0", "more": ["Go on."] }));
        assert_eq!(came["words"], "Hello.");
        assert!(talks.starts() == 2 && talks.heard().contains(r#""content":"All of it.""#), "{}", talks.heard());
        end(&talks.id);
    }

    #[test]
    fn a_version_that_is_not_understood_or_brings_tools_of_its_own_is_said_and_not_used() {
        let init = r#"raw {"type":"system","subtype":"init","session_id":"s","tools":["Bash"],"mcp_servers":[{"name":"dry","status":"connected"}],"claude_code_version":"10.0.0"}"#;
        let talks = Talks::new("version", &[init, "sleep 60"]);
        let why = talks.asks(json!({}), &Stop::new()).unwrap_err();
        assert!(why.contains("tools of its own (Bash)") && why.contains("version 10.0.0"), "{why}");
        assert!(!is_alive(&talks.process()));
        let older = Player::new("older", "#!/bin/sh\necho \"error: unknown option '--permission-prompts'\" >&2; exit 1\n");
        let talks = Talks { player: older, ..Talks::new("older-one", &[]) };
        assert!(talks.asks(json!({}), &Stop::new()).unwrap_err().ends_with("This version of it is not understood here."));
    }
}
