//! The worker: does the one slow thing an instance's run waits for, and
//! gives back what came of it. It asks the model, or runs a tool in the
//! instance's folder. Either may take minutes, so each call has a thread
//! of its own (`hosting/jobs.rs` starts it).
//!
//! It only does. What to do is decided in `instances::jobs`, and what to
//! make of the answer in `instances::heard`:
//!
//! ```text
//!   Job { waits_for: Model(request) } ──► the tools of the MCP servers it needs join it: each is started
//!                                         and listed when first needed (`serving.rs`)
//!                                     ──► the instance's artifacts, as its files are now, join it (`seeing.rs`)
//!                                     ──► send it to the model server ──► Heard::Replied
//!                                              └─ the answer so far ──► growing.rs, to be shown
//!   Job { waits_for: Tool(call) }     ──► run it on this machine       ──► Heard::CameBack
//!                                         (what a file was before is kept: `before.rs`)
//!                                         a call of the app's own tools (`app-tools`, `app-call`, `app.<tool>`) goes to
//!                                         the app's tool table, by the tool's mark (`tools/model.rs`) ──► Heard::CameBack,
//!                                         or Heard::Asks when the person is asked first
//!                                         a call named `server.tool` goes to that MCP server (`serving.rs`)
//! ```
//!
//! A tool takes effect on a `NativeMachine` rooted at the instance's folder:
//!
//! ```text
//!   toolbox.run_on(call) ──► RememberingMachine ──► NativeMachine ──► the folder's files (`DiskFolder`)
//!                              │ keeps what a file was,            └─► a shell started there (`run-command`)
//!                              │ before its first write
//! ```
//!
//! A command on this machine runs only after the person's yes. The engine
//! asks, by the tool's card; `never_asked` below refuses a call whose card
//! was made not to ask. An MCP server is a program too, and starts only
//! after a yes of its own, kept in the run; `serving.rs` looks there
//! before every start.
//!
//! The job's `Stop` ends either: a command is killed, and a model call's
//! connection is closed, so the server stops writing too.
//!
//! (Java: `Worker` is an interface. `OnThisMachine` is the class the desktop uses;
//! `Scripted` is the one the tests use, with the model's replies written out.)

use std::path::PathBuf;

use dry_agent::{Http, NativeMachine, Stop, Transport, session, toolbox};
use dry_core::engine::wire::Growing;
use dry_core::engine::{Agent, Call, Card, Heard, MOST_ORIGINAL, Original, Originals, RememberingMachine, Request, Want};

use super::before::InState;
use super::{Job, folders, growing, read, sealed, seeing, serving};
use crate::store::Store;

/// Does one slow thing an instance's run waits for: asks the model, or runs
/// a tool in the instance's folder. `Ok` is what the run should hear; `Err`
/// is why nothing came back, in a sentence. It decides nothing. A `stop` that
/// is set ends the work within about a fifth of a second.
// (`: Send + Sync`: one worker is shared by every background thread at once.)
pub trait Worker: Send + Sync {
    fn work(&self, job: &Job, stop: &Stop) -> Result<Heard, String>;
}

/// The desktop's worker: the model is asked over HTTP, and the tools work in
/// the instance's folder (`folders.rs`). `root` is the state folder on disk.
pub struct OnThisMachine {
    pub root: PathBuf,
}

impl Worker for OnThisMachine {
    fn work(&self, job: &Job, stop: &Stop) -> Result<Heard, String> {
        match &job.waits_for {
            Want::Model(plain) => {
                // What is sent is decided here, just before it goes: the plain
                // request, or the one that ends with the instance's artifacts
                // as they are now. `plain` stays what the run waits for.
                let store = crate::state::open(&self.root)?;
                // The tools of the MCP servers this request needs are added
                // first: a server that does not run yet is started now.
                let with_servers = with_served(store.as_ref(), job, plain, stop)?;
                let (job, plain) = match &with_servers {
                    Some((job, plain)) => (job, plain),
                    None => (job, plain),
                };
                let request = seeing::asked(store.as_ref(), job, plain)?;
                // The store is let go before the wait: the answer may take minutes.
                drop(store);
                if job.agent.endpoint.api == dry_core::engine::wire::session::NAME {
                    return self.in_a_session(job, &request, stop);
                }
                // No time limit on the answer, by the owner's rule: a model may
                // think as long as it needs. Only the person's stop, or a run
                // that now wants something else, ends it before its end.
                let transport = Http::new(stop.clone());
                let reply = transport.send(&job.agent.endpoint, &request, &mut |so_far| growing::keep(&job.id, so_far))?;
                Ok(Heard::Replied { status: reply.status, body: reply.body })
            }
            Want::Tool(call) => {
                if let Some(why) = never_asked(&job.agent, call) {
                    return Ok(Heard::CameBack { words: why, failed: true });
                }
                let store = crate::state::open(&self.root)?;
                // A call of the app's own tools: the app does it, by the
                // tool's mark, asking the person first where it asks
                // (`tools/model.rs`). Looked at before anything else, so
                // such a call is never given to a server or to the folder.
                if let Some(heard) = crate::tools::model::work(store.as_ref(), &job.agent, &job.run, call, &job.id, &stop.flag()) {
                    return Ok(heard);
                }
                // One of the program's own: it does it, and says what came of it.
                if job.agent.engine.has_its_own() && !job.agent.cards.iter().any(|card| card.name == call.name) {
                    drop(store);
                    return self.done_by_the_program(job, call, stop);
                }
                let instance = read(store.as_ref(), &job.id)?.instance;
                let files = folders::open(store.as_ref(), &instance)?;
                // A tool of an MCP server: the server does it, started in
                // the instance's folder if it does not run.
                if job.agent.engine.served(&call.name).is_some() {
                    let mut machine = NativeMachine::new(files, stop.clone()).with_programs_of(&job.id);
                    return Ok(serving::call(job, call, &mut machine));
                }
                let mut originals = InState { root: &self.root, id: &job.id };
                // Made here, for this one call: the terminal in it, and the
                // machine, watch this job's stop flag, and kill their
                // command when it is set.
                let tools = toolbox(files.top(), stop.clone());
                let mut machine = NativeMachine::new(files, stop.clone());
                Ok(tools.run_on(call, &mut RememberingMachine::new(&mut machine, &mut originals)))
            }
            Want::Person(_) | Want::Nothing => Err(format!("{}: the run waits for the person, so there is nothing to do in the background", job.id)),
        }
    }
}

impl OnThisMachine {
    /// Ask a program inside its own session, which goes on from call to call.
    fn in_a_session(&self, job: &Job, request: &Request, stop: &Stop) -> Result<Heard, String> {
        let endpoint = &job.agent.endpoint;
        let file = endpoint.program.as_ref().map(|program| program.file.as_str()).unwrap_or_default();
        let found = crate::models::programs::find(file).ok_or_else(|| format!("{file}: not found on this computer. Try again once it is there."))?;
        let grows = &mut |so_far: &Growing| growing::keep(&job.id, so_far);
        let reply = match job.agent.engine.has_its_own() {
            true => session::ask_its_own(&job.id, &found, endpoint, request, &session::Own { folder: &self.folder_of(job)?, run: &job.run }, stop, grows)?,
            false => session::ask(&job.id, &found, endpoint, &serving::with_pictures(&job.id, request), stop, grows)?,
        };
        Ok(Heard::Replied { status: reply.status, body: reply.body })
    }

    /// Wait for a call the program does with its own tools. What it says a
    /// file was before is kept, as for dry's own.
    fn done_by_the_program(&self, job: &Job, call: &Call, stop: &Stop) -> Result<Heard, String> {
        let done = session::call(&job.id, call, &job.run, stop)?;
        if let Some((path, before)) = done.wrote
            && let Ok(inside) = std::path::Path::new(&path).strip_prefix(self.folder_of(job)?)
        {
            let (mut originals, inside) = (InState { root: &self.root, id: &job.id }, inside.to_string_lossy());
            if !originals.holds(&inside)? {
                let original = match before {
                    Some(text) if text.len() > MOST_ORIGINAL => Original::NotKept(format!("It was larger than {} KB, so it was not kept.", MOST_ORIGINAL / 1024)),
                    Some(text) => Original::Text(text),
                    None => Original::Nothing,
                };
                originals.keep(&inside, &original)?;
            }
        }
        Ok(done.heard)
    }

    /// The folder its run works in, by its real path.
    fn folder_of(&self, job: &Job) -> Result<PathBuf, String> {
        let store = crate::state::open(&self.root)?;
        let instance = read(store.as_ref(), &job.id)?.instance;
        let top = folders::open(store.as_ref(), &instance)?.top().to_path_buf();
        Ok(std::fs::canonicalize(&top).unwrap_or(top))
    }
}

/// The job and its plain request with the tools of its MCP servers added,
/// when its next request needs any: each server the phase offers a tool
/// of, and the person said yes to, is started if it does not run, and
/// listed if it never was. `None`: the request needs no server, and
/// nothing was started. The sealed file writes the request, as it writes
/// every request, from an agent that has the servers' cards for this one ask.
fn with_served(store: &dyn Store, job: &Job, plain: &Request, stop: &Stop) -> Result<Option<(Job, Request)>, String> {
    if job.agent.servers_needed(&job.run).is_empty() {
        return Ok(None);
    }
    let instance = read(store, &job.id)?.instance;
    let files = folders::open(store, &instance)?;
    let mut machine = NativeMachine::new(files, stop.clone()).with_programs_of(&job.id);
    let listed = serving::listed(job, &mut machine)?;
    let agent = job.agent.with_served(&listed);
    let request = match sealed::want(&agent, &job.run)? {
        Want::Model(request) => request,
        // The job was made for a run that waits for the model, so this
        // does not happen; if it did, the plain request is still the truth.
        _ => plain.clone(),
    };
    Ok(Some((Job { agent, ..job.clone() }, request)))
}

/// Why a call must not run on this machine, if it must not: here the tool
/// asks the person before each call, and the instance's own card for it
/// does not, so nobody was asked.
///
/// The engine asks by the cards kept with the instance (`instance.json`),
/// as they were when it started. Cards made where nobody is asked (a
/// page's kernel) would let a command through here, with all of the
/// person's rights; this is the one place every tool call on this machine
/// passes, so it is checked here too. The model is told, and the run goes on.
///
/// `host::offered` is the cards of the very toolbox `work` runs the call
/// with: a tool that is not offered (a command on Windows) is not in it
/// either, so what passes here unasked cannot be a command.
fn never_asked(agent: &Agent, call: &Call) -> Option<String> {
    let asks = |cards: &[Card]| cards.iter().any(|card| card.name == call.name && card.asks);
    if !asks(&crate::host::offered()) || asks(&agent.cards) {
        return None;
    }
    Some(format!("{}: not run. On this machine the person is asked before each command, and this instance was not started to ask.", call.name))
}

/// A worker for tests: the model's replies come from a list, in order; the
/// tools run for real, as `OnThisMachine` runs them, in a folder on disk.
#[cfg(test)]
pub struct Scripted {
    // (`Mutex`: `work` only borrows `&self`, and takes the next reply off the list.)
    replies: std::sync::Mutex<Vec<Heard>>,
    tools: OnThisMachine,
}

#[cfg(test)]
impl Scripted {
    /// The model will answer with these, first to last; tools work under `root`.
    pub fn new(replies: Vec<Heard>, root: PathBuf) -> Scripted {
        Scripted { replies: std::sync::Mutex::new(replies), tools: OnThisMachine { root } }
    }
}

#[cfg(test)]
impl Worker for Scripted {
    fn work(&self, job: &Job, stop: &Stop) -> Result<Heard, String> {
        if !matches!(job.waits_for, Want::Model(_)) {
            return self.tools.work(job, stop);
        }
        let mut replies = self.replies.lock().map_err(|_| "the list of replies is broken".to_string())?;
        if replies.is_empty() {
            return Err("The script has no more replies.".to_string());
        }
        Ok(replies.remove(0))
    }
}

#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::super::{ENGINE, Outcome, Steer, all, before, folder, heard, jobs, shown, start, start_in, steer};
    use crate::host;
    use super::*;
    use crate::store::{Files, Store};
    use dry_core::engine::{Call, Endpoint, KeyAs, Request};
    use dry_core::instances::{Begin, Who};
    use serde_json::json;
    use std::path::Path;

    const LOCAL: &str = "The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

    /// A state folder of its own for one test, gone when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Scratch {
            let root = std::env::temp_dir().join(format!("dry-worker-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("models")).unwrap();
            std::fs::write(root.join("models/local.md"), LOCAL).unwrap();
            Scratch(root)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A chat reply's body: words, and calls as (id, name, values as JSON text).
    fn reply(words: &str, calls: &[(&str, &str, &str)]) -> Heard {
        let mut tool_calls = Vec::new();
        for (id, name, with) in calls {
            tool_calls.push(json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with } }));
        }
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": tool_calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    /// A job for the instance `helper-1` of a store, asking for this.
    fn job(store: &dyn Store, waits_for: Want) -> Job {
        let whole = read(store, "helper-1").unwrap();
        Job { id: "helper-1".into(), agent: whole.instance.agent.unwrap(), run: whole.run, waits_for }
    }

    /// Do every job there is, one round after another, as the host does
    /// on threads of their own, until no run waits for the model or a tool.
    fn until_waiting(store: &dyn Store, worker: &dyn Worker) {
        loop {
            let to_do = jobs(&all(store, &mut Vec::new()), &[]);
            if to_do.start.is_empty() {
                return;
            }
            for job in to_do.start {
                let came = worker.work(&job, &Stop::new());
                assert_ne!(heard(store, &job.id, &job.waits_for, came), Ok(Outcome::Dropped));
            }
        }
    }

    #[test]
    fn here_runs_a_tool_in_the_instance_folder() {
        let scratch = Scratch::new("tool");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        let write = Call { id: "a".into(), name: "write".into(), with: json!({ "path": "notes.txt", "text": "hello\n" }) };
        let came = OnThisMachine { root: scratch.0.clone() }.work(&job(&store, Want::Tool(write)), &Stop::new());
        assert!(matches!(came, Ok(Heard::CameBack { failed: false, .. })), "{came:?}");
        assert_eq!(std::fs::read_to_string(scratch.0.join("folders/helper-1/notes.txt")).unwrap(), "hello\n");
    }

    #[test]
    fn a_model_server_that_is_down_is_a_sentence() {
        let endpoint = Endpoint::read("down", "Nobody.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        let scratch = Scratch::new("down");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        let mut job = job(&store, Want::Nothing);
        job.agent.endpoint = endpoint;
        job.waits_for = Want::Model(Request { path: "/chat/completions".into(), headers: Vec::new(), key: KeyAs::Bearer, body: json!({}) });
        let problem = OnThisMachine { root: scratch.0.clone() }.work(&job, &Stop::new()).unwrap_err();
        assert!(problem.starts_with("Could not reach the model server at http://127.0.0.1:1/v1"), "{problem}");
    }

    /// The server writes a few words and then says nothing more: they are
    /// there to be shown, and the stop cuts the call off.
    #[test]
    fn the_words_of_a_model_are_seen_while_it_writes_and_a_stop_cuts_it_off() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let serving = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            let event = json!({ "choices": [{ "index": 0, "delta": { "content": "Once upon" } }] });
            write!(connection, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\ndata: {event}\n\n").unwrap();
            // Read until the other side closes the connection.
            let mut rest = Vec::new();
            let _ = connection.read_to_end(&mut rest);
        });
        let scratch = Scratch::new("growing");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        let request = Request { path: "/chat/completions".into(), headers: Vec::new(), key: KeyAs::Bearer, body: json!({}) };
        let mut job = job(&store, Want::Model(request));
        // An id no other test has: the answers in progress are the whole program's.
        job.id = "worker-growing".into();
        job.agent.endpoint.address = format!("http://{address}/v1");
        let stop = Stop::new();
        let button = stop.clone();
        // The person reads the words, then stops it.
        let reading = std::thread::spawn(move || {
            for _ in 0..500 {
                if let Some(growing) = growing::of("worker-growing") {
                    button.stop();
                    return growing.words;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            button.stop();
            String::new()
        });
        let came = OnThisMachine { root: scratch.0.clone() }.work(&job, &stop);
        growing::forget("worker-growing");
        assert_eq!(reading.join().unwrap(), "Once upon");
        assert_eq!(came, Err("The model call was stopped.".to_string()));
        // Ends only because the connection was closed.
        serving.join().unwrap();
    }

    /// A model server for one ask: it takes the request whole, answers
    /// with `words` as the chat API streams them, and gives back the
    /// request's body as it was sent.
    fn one_answer_server(words: &str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let said = json!({ "choices": [{ "index": 0, "delta": { "content": words } }] });
        let ended = json!({ "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }] });
        let serving = std::thread::spawn(move || {
            let (mut connection, _) = listener.accept().unwrap();
            // The headers say how long the body is; read until all of it is here.
            let (mut received, mut part) = (Vec::new(), [0u8; 8192]);
            let body = loop {
                let size = connection.read(&mut part).unwrap();
                received.extend_from_slice(&part[..size]);
                let text = String::from_utf8_lossy(&received).to_string();
                let Some((headers, body)) = text.split_once("\r\n\r\n") else { continue };
                let length = headers.to_lowercase().lines().find_map(|line| line.strip_prefix("content-length:").map(|length| length.trim().parse::<usize>().unwrap()));
                if size == 0 || length.is_some_and(|length| body.len() >= length) {
                    break body.to_string();
                }
            };
            write!(connection, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\ndata: {said}\n\ndata: {ended}\n\ndata: [DONE]\n\n").unwrap();
            body
        });
        (address, serving)
    }

    /// The whole of step 3 on the desktop: the artifact tool writes the
    /// file, the worker looks at it just before the ask, the model server
    /// is sent it, and the run that is kept never holds it.
    #[test]
    fn the_model_is_sent_the_artifacts_as_they_are_and_the_run_keeps_none_of_them() {
        let (address, serving) = one_answer_server("Step two is to answer.");
        let scratch = Scratch::new("seeing");
        std::fs::write(scratch.0.join("models/local.md"), LOCAL.replace("http://127.0.0.1:8873/v1", &address)).unwrap();
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        // An id no other test has: the answer in progress is kept by id for
        // the whole program (`growing.rs`), and tests run side by side.
        let id = "worker-seeing";
        std::fs::rename(scratch.0.join("instances/helper-1"), scratch.0.join("instances").join(id)).unwrap();
        let here = OnThisMachine { root: scratch.0.clone() };
        let whole = read(&store, id).unwrap();
        let make = Call { id: "a".into(), name: "artifact".into(), with: json!({ "name": "plan", "text": "1. read\n2. answer\n" }) };
        let makes = Job { id: id.into(), agent: whole.instance.agent.unwrap(), run: whole.run, waits_for: Want::Tool(make) };
        assert!(matches!(here.work(&makes, &Stop::new()), Ok(Heard::CameBack { failed: false, .. })));
        assert_eq!(std::fs::read_to_string(scratch.0.join("folders").join(id).join("artifacts/plan.md")).unwrap(), "1. read\n2. answer\n");

        steer(&store, id, Steer::Say("What is step two?".into()), &host::offered()).unwrap();
        let asks = jobs(&all(&store, &mut Vec::new()), &[]).start.remove(0);
        let Want::Model(plain) = &asks.waits_for else { panic!("{:?}", asks.waits_for) };
        assert!(!plain.body.to_string().contains("Your artifacts now"), "what the run waits for is the plain request");
        let came = here.work(&asks, &Stop::new());
        growing::forget(id);
        let sent: serde_json::Value = serde_json::from_str(&serving.join().unwrap()).unwrap();
        // Last in the request, after the person's words, so all before it stays the same.
        let last = sent["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap();
        assert_eq!(last, "What is step two?\n\nYour artifacts now:\n\n### plan (17 characters)\n\n1. read\n2. answer");

        assert_eq!(heard(&store, id, &asks.waits_for, came), Ok(Outcome::Heard));
        assert_eq!(read(&store, id).unwrap().run.reply(), Some("Step two is to answer."));
        let kept = std::fs::read_to_string(scratch.0.join("instances").join(id).join("run.json")).unwrap();
        assert!(!kept.contains("Your artifacts now") && !kept.contains("2. answer"), "{kept}");
    }

    #[test]
    fn a_stopped_command_comes_back_stopped() {
        let scratch = Scratch::new("stop");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        let sleep = Call { id: "a".into(), name: "terminal".into(), with: json!({ "command": "sleep 30" }) };
        let job = job(&store, Want::Tool(sleep));
        let stop = Stop::new();
        let button = stop.clone();
        let pressed = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            button.stop();
        });
        let began = std::time::Instant::now();
        let came = OnThisMachine { root: scratch.0.clone() }.work(&job, &stop);
        pressed.join().unwrap();
        assert!(began.elapsed().as_secs() < 10, "the command was killed, not waited for");
        let Ok(Heard::CameBack { words, failed }) = came else { panic!("{came:?}") };
        assert!(failed && words.ends_with("[stopped by the person]"), "{words}");
    }

    #[test]
    fn a_whole_run_reads_a_file_and_the_reply_is_kept() {
        let scratch = Scratch::new("whole");
        let store = Files::new(&scratch.0);
        std::fs::create_dir_all(scratch.0.join("folders/helper-1")).unwrap();
        std::fs::write(scratch.0.join("folders/helper-1/notes.txt"), "one\ntwo\n").unwrap();
        start(&store, ENGINE, None, &host::offered()).unwrap();
        steer(&store, "helper-1", Steer::Say("What is in notes.txt?".into()), &host::offered()).unwrap();
        let script = vec![reply("I will read it.", &[("a", "read", "{\"path\":\"notes.txt\"}")]), reply("It says one, then two.", &[])];
        until_waiting(&store, &Scripted::new(script, scratch.0.clone()));

        let whole = read(&store, "helper-1").unwrap();
        assert_eq!(whole.run.reply(), Some("It says one, then two."));
        let lines = shown::turns(&whole.run, &Default::default(), &LANGUAGES[0]);
        let said: Vec<String> = lines.iter().map(|line| format!("{} | {}{}", line.words("who"), line.words("said"), line.words("back"))).collect();
        assert_eq!(said, ["You | What is in notes.txt?", "The model | I will read it.", "read: notes.txt |    1  one\n   2  two", "The model | It says one, then two."]);
        assert_eq!(whole.shown().instance.doing, dry_core::instances::Doing::Waiting);
    }

    #[test]
    fn a_terminal_call_the_person_refuses_never_runs() {
        let scratch = Scratch::new("refused");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        steer(&store, "helper-1", Steer::Say("Make a file with the terminal".into()), &host::offered()).unwrap();
        let script = vec![reply("", &[("a", "terminal", "{\"command\":\"touch made.txt\"}")]), reply("Then I will not.", &[])];
        let worker = Scripted::new(script, scratch.0.clone());
        until_waiting(&store, &worker);
        let question = shown::question(&read(&store, "helper-1").unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("it asks first");

        let no = Steer::Allow { call: question.words("call").to_string(), yes: false, by: Who::Here };
        assert_eq!(steer(&store, "helper-1", no, &host::offered()), Ok("helper-1: told no".into()));
        until_waiting(&store, &worker);
        let whole = read(&store, "helper-1").unwrap();
        assert_eq!(whole.run.reply(), Some("Then I will not."));
        assert!(!Path::new(&scratch.0.join("folders/helper-1/made.txt")).exists(), "the command never ran");
    }

    /// The person's project, which holds the app's own state (`Scratch` is
    /// `project/state`), and `helper-1` started in it; its state.
    fn in_a_project(scratch: &Scratch) -> (PathBuf, PathBuf, Files) {
        let project = scratch.0.join("project");
        std::fs::create_dir_all(project.join("state/models")).unwrap();
        std::fs::write(project.join("state/models/local.md"), LOCAL).unwrap();
        std::fs::write(project.join("notes.txt"), "one\ntwo\n").unwrap();
        let state = project.join("state");
        let store = Files::new(&state);
        let chosen = project.to_str().unwrap();
        start_in(&store, ENGINE, None, &Begin::in_folder(chosen), &host::offered()).unwrap();
        (std::fs::canonicalize(project).unwrap(), state, store)
    }

    /// Run one tool call of `helper-1`, as the app does; its words, and
    /// whether it failed.
    fn run(state: &Path, store: &dyn Store, tool: &str, with: serde_json::Value) -> (String, bool) {
        let call = Call { id: "a".into(), name: tool.into(), with };
        match (OnThisMachine { root: state.to_path_buf() }).work(&job(store, Want::Tool(call)), &Stop::new()) {
            Ok(Heard::CameBack { words, failed }) => (words, failed),
            other => panic!("{other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_instance_works_in_the_folder_chosen_and_never_reaches_the_apps_state_there() {
        let scratch = Scratch::new("chosen");
        let (project, state, store) = in_a_project(&scratch);
        assert_eq!(read(&store, "helper-1").unwrap().instance.works_in.as_deref(), project.to_str());
        assert!(!run(&state, &store, "write", json!({ "path": "made.txt", "text": "x" })).1, "not refused");
        assert_eq!(std::fs::read_to_string(project.join("made.txt")).unwrap(), "x");
        assert!(!state.join("folders/helper-1").exists(), "no folder of its own is made");

        let kept = std::fs::read(state.join("instances/helper-1/instance.json")).unwrap();
        std::os::unix::fs::symlink(&state, project.join("door")).unwrap();
        std::os::unix::fs::symlink(state.join("models/local.md"), project.join("model.md")).unwrap();
        // The person's own engines are beside the state (`store/personal.rs`), and as closed.
        std::fs::create_dir_all(project.join("personal/engines")).unwrap();
        std::fs::write(project.join("personal/engines/mine.md"), "the address of nothing").unwrap();
        // Where the disk tells capitals apart, `STATE` is another folder, and no way in.
        let capitals = project.join("STATE").exists().then_some("STATE/models/local.md");
        for path in ["personal/engines/mine.md", "state/models/local.md", "src/../state/models/local.md", "../project/state/models/local.md", "door/models/local.md", "model.md", "state/instances/helper-1/instance.json"].into_iter().chain(capitals) {
            let (words, failed) = run(&state, &store, "read", json!({ "path": path }));
            assert!(failed && !words.contains("address"), "read {path}: {words}");
            let (words, failed) = run(&state, &store, "write", json!({ "path": path, "text": "forged" }));
            assert!(failed, "write {path}: {words}");
            let (words, failed) = run(&state, &store, "edit", json!({ "path": path, "old": "small", "new": "other" }));
            assert!(failed, "edit {path}: {words}");
        }
        assert_eq!(std::fs::read_to_string(state.join("models/local.md")).unwrap(), LOCAL);
        assert_eq!(std::fs::read(state.join("instances/helper-1/instance.json")).unwrap(), kept);
        assert_eq!(std::fs::read_to_string(project.join("personal/engines/mine.md")).unwrap(), "the address of nothing");
        assert_eq!(before::known(&store, "helper-1").unwrap(), ["made.txt"], "nothing refused is listed as changed");
    }

    #[test]
    fn a_chosen_folder_is_shown_to_another_device_by_its_last_part_only() {
        let scratch = Scratch::new("last-part");
        let (project, state, store) = in_a_project(&scratch);
        let parent = project.parent().unwrap().to_str().unwrap().to_string();
        assert_eq!(read(&store, "helper-1").unwrap().shown().instance.folder, "project");
        // Nor when the folder is gone, and the reason is what is sent.
        std::fs::rename(&project, scratch.0.join("moved")).unwrap();
        let moved = Files::new(&scratch.0.join("moved/state"));
        let call = Call { id: "a".into(), name: "read".into(), with: json!({ "path": "notes.txt" }) };
        let why = OnThisMachine { root: scratch.0.join("moved/state") }.work(&job(&moved, Want::Tool(call)), &Stop::new()).unwrap_err();
        assert!(why.starts_with("The folder it works in is not there") && !why.contains(&parent), "{why}");
        assert!(!state.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_put_in_place_of_the_chosen_folder_is_not_followed() {
        let scratch = Scratch::new("swapped");
        let state = scratch.0.join("state");
        std::fs::create_dir_all(state.join("models")).unwrap();
        std::fs::write(state.join("models/local.md"), LOCAL).unwrap();
        let (chosen, other) = (scratch.0.join("chosen"), scratch.0.join("other"));
        std::fs::create_dir_all(&chosen).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        let store = Files::new(&state);
        start_in(&store, ENGINE, None, &Begin::in_folder(chosen.to_str().unwrap()), &host::offered()).unwrap();
        std::fs::remove_dir(&chosen).unwrap();
        std::os::unix::fs::symlink(&other, &chosen).unwrap();
        let call = Call { id: "a".into(), name: "write".into(), with: json!({ "path": "a.txt", "text": "x" }) };
        let came = OnThisMachine { root: state }.work(&job(&store, Want::Tool(call)), &Stop::new());
        assert!(came.is_err(), "{came:?}");
        assert!(!other.join("a.txt").exists());
    }

    #[test]
    fn a_command_from_the_tool_table_runs_in_the_folder_on_this_machine() {
        let scratch = Scratch::new("run-command");
        let (project, state, store) = in_a_project(&scratch);
        assert_eq!(run(&state, &store, "run-command", json!({ "command": "wc -l < notes.txt | tr -d ' '" })), ("2\n[exit 0]".into(), false));
        assert_eq!(run(&state, &store, "run-command", json!({ "command": "echo made > by-command.txt; exit 3" })), ("[exit 3]".into(), true));
        assert_eq!(std::fs::read_to_string(project.join("by-command.txt")).unwrap(), "made\n");
        let (names, failed) = run(&state, &store, "list-files", json!({}));
        assert_eq!((names.as_str(), failed), ("by-command.txt\nnotes.txt\nstate/", false));
        // The app's own state stays closed to a list, as to a read.
        let (words, failed) = run(&state, &store, "list-files", json!({ "path": "state/models" }));
        assert!(failed && words.contains("the app's own"), "{words}");
        // What a command changed is not listed as changed: no command goes through the file tools.
        assert!(before::known(&store, "helper-1").unwrap().is_empty());
    }

    #[test]
    fn a_run_command_call_asks_first_here_and_one_the_person_refuses_never_runs() {
        let scratch = Scratch::new("run-command-refused");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        steer(&store, "helper-1", Steer::Say("Make a file with a command".into()), &host::offered()).unwrap();
        let script = vec![reply("", &[("a", "run-command", "{\"command\":\"touch made.txt\"}")]), reply("Then I will not.", &[])];
        let worker = Scripted::new(script, scratch.0.clone());
        until_waiting(&store, &worker);
        let question = shown::question(&read(&store, "helper-1").unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("it asks first");
        assert!(question.words("asks").starts_with("run-command\n"), "{}", question.words("asks"));

        let no = Steer::Allow { call: question.words("call").to_string(), yes: false, by: Who::Here };
        assert_eq!(steer(&store, "helper-1", no, &host::offered()), Ok("helper-1: told no".into()));
        until_waiting(&store, &worker);
        assert_eq!(read(&store, "helper-1").unwrap().run.reply(), Some("Then I will not."));
        assert!(!Path::new(&scratch.0.join("folders/helper-1/made.txt")).exists(), "the command never ran");
    }

    #[test]
    fn a_run_command_call_the_person_allows_runs_and_its_output_reaches_the_model() {
        let scratch = Scratch::new("run-command-allowed");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        steer(&store, "helper-1", Steer::Say("Say hi with a command".into()), &host::offered()).unwrap();
        let script = vec![reply("", &[("a", "run-command", "{\"command\":\"echo hi\"}")]), reply("It said hi.", &[])];
        let worker = Scripted::new(script, scratch.0.clone());
        until_waiting(&store, &worker);
        let question = shown::question(&read(&store, "helper-1").unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("it asks first");
        let yes = Steer::Allow { call: question.words("call").to_string(), yes: true, by: Who::Here };
        steer(&store, "helper-1", yes, &host::offered()).unwrap();
        until_waiting(&store, &worker);
        let whole = read(&store, "helper-1").unwrap();
        assert_eq!(whole.run.reply(), Some("It said hi."));
        let lines = shown::turns(&whole.run, &Default::default(), &LANGUAGES[0]);
        assert!(lines.iter().any(|line| line.words("back").ends_with("hi\n[exit 0]")), "the output is in the run");
    }

    /// The engine asks by the cards kept with the instance. Cards made
    /// where nobody is asked (a page's kernel) must not let a command run
    /// on the person's own machine without a yes.
    #[test]
    fn a_command_whose_card_does_not_ask_is_not_run_on_this_machine() {
        let scratch = Scratch::new("unasked");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        for tool in ["run-command", "terminal"] {
            let touch = Call { id: "a".into(), name: tool.into(), with: json!({ "command": "touch made.txt" }) };
            let mut job = job(&store, Want::Tool(touch));
            for card in &mut job.agent.cards {
                card.asks = false;
            }
            let came = OnThisMachine { root: scratch.0.clone() }.work(&job, &Stop::new());
            let Ok(Heard::CameBack { words, failed }) = came else { panic!("{came:?}") };
            assert!(failed && words.starts_with(&format!("{tool}: not run.")), "{words}");
        }
        assert!(!scratch.0.join("folders/helper-1/made.txt").exists(), "no command ran");
        // A file tool asks nobody anywhere, and runs as before.
        let write = Call { id: "a".into(), name: "write".into(), with: json!({ "path": "notes.txt", "text": "x\n" }) };
        let mut job = job(&store, Want::Tool(write));
        job.agent.cards.iter_mut().for_each(|card| card.asks = false);
        assert!(matches!(OnThisMachine { root: scratch.0.clone() }.work(&job, &Stop::new()), Ok(Heard::CameBack { failed: false, .. })));
    }

    #[test]
    fn a_stopped_run_command_comes_back_stopped() {
        let scratch = Scratch::new("run-command-stop");
        let store = Files::new(&scratch.0);
        start(&store, ENGINE, None, &host::offered()).unwrap();
        let sleep = Call { id: "a".into(), name: "run-command".into(), with: json!({ "command": "sleep 30" }) };
        let job = job(&store, Want::Tool(sleep));
        let stop = Stop::new();
        let button = stop.clone();
        let pressed = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            button.stop();
        });
        let began = std::time::Instant::now();
        let came = OnThisMachine { root: scratch.0.clone() }.work(&job, &stop);
        pressed.join().unwrap();
        assert!(began.elapsed().as_secs() < 10, "the command was killed, not waited for");
        let Ok(Heard::CameBack { words, failed }) = came else { panic!("{came:?}") };
        assert!(failed && words.ends_with("[stopped by the person]"), "{words}");
    }

    /// What is closed is looked up at each call, not once at the start.
    #[cfg(unix)]
    #[test]
    fn a_state_moved_after_the_start_stays_closed() {
        let scratch = Scratch::new("state-moved");
        let (state, chosen) = (scratch.0.join("state"), scratch.0.join("chosen"));
        std::fs::create_dir_all(state.join("models")).unwrap();
        std::fs::write(state.join("models/local.md"), LOCAL).unwrap();
        std::fs::create_dir_all(&chosen).unwrap();
        start_in(&Files::new(&state), ENGINE, None, &Begin::in_folder(chosen.to_str().unwrap()), &host::offered()).unwrap();
        // Into the folder, its old name a link to it.
        let inside = chosen.join("kept");
        std::fs::rename(&state, &inside).unwrap();
        std::os::unix::fs::symlink(&inside, &state).unwrap();
        for root in [&state, &inside] {
            let (words, failed) = run(root, &Files::new(root), "read", json!({ "path": "kept/models/local.md" }));
            assert!(failed && words.contains("the app's own"), "{words}");
        }
        // The folder itself is the state now.
        let call = Call { id: "a".into(), name: "read".into(), with: json!({ "path": "models/local.md" }) };
        for (from, to) in [("instances", "instances"), ("models", "models")] {
            std::fs::rename(inside.join(from), chosen.join(to)).unwrap();
        }
        let store = Files::new(&chosen);
        assert!(OnThisMachine { root: chosen.clone() }.work(&job(&store, Want::Tool(call)), &Stop::new()).is_err());
    }

    #[test]
    fn what_it_changed_is_compared_with_what_was_there_first() {
        let scratch = Scratch::new("changed");
        let (project, state, store) = in_a_project(&scratch);
        std::fs::write(project.join("a.bin"), [0xff, 0xfe, 0x00]).unwrap();
        run(&state, &store, "write", json!({ "path": "notes.txt", "text": "one\n2\n" }));
        run(&state, &store, "edit", json!({ "path": "./notes.txt", "old": "2", "new": "2\nthree" }));
        run(&state, &store, "write", json!({ "path": "new.txt", "text": "x\n" }));
        run(&state, &store, "write", json!({ "path": "a.bin", "text": "now text" }));
        // What a command changes is not seen here, as the page says.
        run(&state, &store, "terminal", json!({ "command": "echo y > by-command.txt" }));
        let here = crate::instances::steered::Steered::known_here(&crate::instances::kept::Kept::new(&store), "helper-1").unwrap();
        let records = shown::changed(shown::On::ThisMachine, Some(&here), &LANGUAGES[0]);
        let titles: Vec<String> = records.iter().map(|one| one.words("title").to_string()).collect();
        assert_eq!(titles[..2], ["notes.txt: 2 lines added, 1 removed", "new.txt: new file"]);
        assert!(titles[2].starts_with("a.bin: changed. Its lines are not shown: "), "{titles:?}");
        assert_eq!(titles.len(), 3);
        assert_eq!(&*records[0].words("lines"), "  one\n- two\n+ 2\n+ three");
    }

    /// The test MCP server (python3, its standard library): `add`, `echo`,
    /// one that fails, one that ends the server, and `env`.
    const CALC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../agent/tests/fixtures/mcp_calc.py");

    /// An engine file of the person's own that names the test server as
    /// `calc`, started so that it writes its process id to `calc.pid` in
    /// the instance's folder, and offers its `add`.
    fn adder() -> String {
        format!("Adds numbers with a server's tool.\n\n## tools\n- read\n\n## mcp\n- calc: /usr/bin/python3 '{CALC}' --pid-file calc.pid\n  - tools: add\n\n## instructions\nYou add numbers with calc.add.\n")
    }

    /// A model server for a whole run: each request is answered with the
    /// next of `replies` (a chat body, whole), and every request's body is
    /// given back as it was sent.
    fn model_server(replies: Vec<serde_json::Value>) -> (String, std::thread::JoinHandle<Vec<serde_json::Value>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/v1", listener.local_addr().unwrap());
        let serving = std::thread::spawn(move || {
            let mut sent = Vec::new();
            for reply in replies {
                let (mut connection, _) = listener.accept().unwrap();
                let (mut received, mut part) = (Vec::new(), [0u8; 8192]);
                let body = loop {
                    let size = connection.read(&mut part).unwrap();
                    received.extend_from_slice(&part[..size]);
                    let text = String::from_utf8_lossy(&received).to_string();
                    let Some((headers, body)) = text.split_once("\r\n\r\n") else { continue };
                    let length = headers.to_lowercase().lines().find_map(|line| line.strip_prefix("content-length:").map(|length| length.trim().parse::<usize>().unwrap()));
                    if size == 0 || length.is_some_and(|length| body.len() >= length) {
                        break body.to_string();
                    }
                };
                sent.push(serde_json::from_str(&body).unwrap());
                let reply = reply.to_string();
                write!(connection, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            }
            sent
        });
        (address, serving)
    }

    /// A chat body, whole: words, and calls as (id, name, values).
    fn chat(words: &str, calls: &[(&str, &str, serde_json::Value)]) -> serde_json::Value {
        let calls: Vec<serde_json::Value> = calls.iter().map(|(id, name, with)| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with.to_string() } })).collect();
        json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] })
    }

    /// A state whose model is the server at `address`, with the engine
    /// file `engines/<engine>.md`, and an instance of it told `words`.
    fn told(test: &str, engine: &str, address: &str, words: &str) -> (Scratch, Files, String) {
        let scratch = Scratch::new(test);
        std::fs::write(scratch.0.join("models/local.md"), LOCAL.replace("http://127.0.0.1:8873/v1", address)).unwrap();
        std::fs::create_dir_all(scratch.0.join("engines")).unwrap();
        std::fs::write(scratch.0.join(format!("engines/{engine}.md")), adder()).unwrap();
        let store = Files::new(&scratch.0);
        let id = start(&store, engine, None, &host::offered()).unwrap().instance.id;
        steer(&store, &id, Steer::Say(words.into()), &host::offered()).unwrap();
        (scratch, store, id)
    }

    /// The names of the tools a request offered the model.
    fn offered_in(request: &serde_json::Value) -> Vec<&str> {
        request["tools"].as_array().unwrap().iter().map(|tool| tool["function"]["name"].as_str().unwrap()).collect()
    }

    /// Whether a process is there. (`kill -0`: only asks.)
    fn is_there(pid: &str) -> bool {
        std::process::Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success()
    }

    /// The whole way on this machine: the engine's file names a server,
    /// the person is asked before it starts and shown its command, the
    /// model is sent exactly the tool the file names, its call is routed
    /// to the server, and the result comes back as the tool's result.
    #[test]
    fn a_server_an_engine_names_is_asked_about_started_listed_called_and_ended_with_its_instance() {
        // (The model calls it by the name it was sent.)
        let calls = [("a", "calc__add", json!({ "a": 1234, "b": 4321 }))];
        let (address, serving) = model_server(vec![chat("", &calls), chat("It is 5555.", &[])]);
        // (An engine's name no other test has: what is kept of a server is by its instance's id.)
        let (scratch, store, id) = told("mcp-flow", "adder-flow", &address, "What is 1234 + 4321?");
        assert_eq!(id, "adder-flow-1");
        let here = OnThisMachine { root: scratch.0.clone() };
        let pid_file = scratch.0.join("folders").join(&id).join("calc.pid");

        // Before anything is sent or started, the person is asked, as for a command.
        until_waiting(&store, &here);
        let question = shown::question(&read(&store, &id).unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("it asks first");
        assert_eq!(&*question.words("title"), "May it run mcp-server on this machine?");
        let asks = question.words("asks").to_string();
        assert!(asks.starts_with("mcp-server\n") && asks.contains("\"name\": \"calc\""), "{asks}");
        assert!(asks.contains(&format!("\"command\": \"/usr/bin/python3 '{CALC}' --pid-file calc.pid\"")), "the exact command is shown: {asks}");
        assert!(!pid_file.exists(), "nothing runs before the yes");

        let yes = Steer::Allow { call: question.words("call").to_string(), yes: true, by: Who::Here };
        assert_eq!(steer(&store, &id, yes, &host::offered()), Ok(format!("{id}: it may run")));
        until_waiting(&store, &here);
        let whole = read(&store, &id).unwrap();
        assert_eq!(whole.run.reply(), Some("It is 5555."));
        assert_eq!(whole.instance.answered_by.values().collect::<Vec<&Who>>(), [&Who::Here]);

        // The model was sent dry's own tool and exactly the one the file names, with the server's own words.
        let sent = serving.join().unwrap();
        // (On the wire the dot of `calc.add` is two underscores: `wire/names.rs`.)
        assert_eq!(offered_in(&sent[0]), ["read", "calc__add"]);
        let add = &sent[0]["tools"][1]["function"];
        assert_eq!(add["description"], "Adds two numbers and gives back their sum.");
        assert_eq!(add["parameters"]["required"], json!(["a", "b"]));
        // The call went to the server, and its answer is the tool's result, in the run and in the next request.
        let lines = shown::turns(&whole.run, &Default::default(), &LANGUAGES[0]);
        assert!(lines.iter().any(|line| &*line.words("back") == "5555"), "the result is in the run");
        let last = sent[1]["messages"].as_array().unwrap().last().unwrap();
        assert_eq!((last["role"].as_str(), last["content"].as_str()), (Some("tool"), Some("5555")));
        assert_eq!(offered_in(&sent[1]), ["read", "calc__add"], "asked again with the same tools, and nobody asked again");

        // The server runs, in the instance's folder, and `list_mcp` says so.
        let server = std::fs::read_to_string(&pid_file).unwrap().trim().to_string();
        assert!(is_there(&server));
        let listed = crate::tools::call(&store, "list_mcp", json!({ "id": id })).unwrap();
        let lines: Vec<&str> = listed.lines().collect();
        assert_eq!(lines[0], "adder-flow-1: its engine, adder-flow, names 1 MCP server.");
        assert_eq!(lines[1..3], ["calc", &format!("  command: /usr/bin/python3 '{CALC}' --pid-file calc.pid")[..]]);
        assert_eq!(lines[3], "  the person: said yes to starting it");
        assert!(lines[4].starts_with("  runs: yes, process "), "{listed}");
        assert_eq!(lines[5], "  tools: calc.add, calc.echo, calc.fail, calc.die, calc.env");

        // The person stops the instance: the host ends its server with it,
        // the next time it looks (`hosting/jobs.rs` calls this).
        steer(&store, &id, Steer::Stop, &host::offered()).unwrap();
        serving::stop_those_stopped(&all(&store, &mut Vec::new()));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while is_there(&server) && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!is_there(&server), "the server {server} still runs after its instance was stopped");
        assert!(crate::tools::call(&store, "list_mcp", json!({ "id": id })).unwrap().contains("  runs: no"));
    }

    #[test]
    fn a_no_to_a_server_is_what_the_model_reads_and_nothing_is_started() {
        let (address, serving) = model_server(vec![chat("I cannot add without it.", &[])]);
        let (scratch, store, id) = told("mcp-no", "adder-no", &address, "What is 2 + 3?");
        let here = OnThisMachine { root: scratch.0.clone() };
        until_waiting(&store, &here);
        let question = shown::question(&read(&store, &id).unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("it asks first");
        let no = Steer::Allow { call: question.words("call").to_string(), yes: false, by: Who::Here };
        assert_eq!(steer(&store, &id, no, &host::offered()), Ok(format!("{id}: told no")));
        until_waiting(&store, &here);
        assert_eq!(read(&store, &id).unwrap().run.reply(), Some("I cannot add without it."));
        // The model was asked without the server's tool, and told why.
        let sent = serving.join().unwrap();
        assert_eq!(offered_in(&sent[0]), ["read"]);
        let told = sent[0]["messages"][0]["content"].as_str().unwrap();
        assert!(told.ends_with("The person said no to starting the MCP server calc, so its tools are not available. Do the work another way, or say what you could not do."), "{told}");
        assert!(!scratch.0.join("folders").join(&id).join("calc.pid").exists(), "the server never started");
        let listed = crate::tools::call(&store, "list_mcp", json!({ "id": id })).unwrap();
        assert!(listed.contains("  the person: said no to starting it") && listed.contains("  runs: no") && listed.contains("  tools: not listed yet"), "{listed}");
    }

    /// An engine file of the person's by the name of one the app carries
    /// stands in its place until it is taken away.
    #[test]
    fn an_engine_file_in_the_state_starts_an_instance_and_stands_in_for_a_carried_engine_until_it_is_removed() {
        let scratch = Scratch::new("mcp-engines");
        std::fs::create_dir_all(scratch.0.join("engines")).unwrap();
        std::fs::write(scratch.0.join("engines/helper.md"), adder()).unwrap();
        std::fs::write(scratch.0.join("engines/broken.md"), "Adds.\n\n## mcp\n- calc\n\n## instructions\nYou add.\n").unwrap();
        let store = Files::new(&scratch.0);
        let helper = start(&store, "helper", None, &host::offered()).unwrap();
        assert_eq!(helper.instance.agent.unwrap().engine.mcp.len(), 1, "the file, not the carried helper");
        assert_eq!(crate::tools::call(&store, "remove", json!({ "kind": "engine", "name": "helper" })), Ok("helper: as the app ships it again".into()));
        assert!(crate::instances::engine_named(&store, "helper").unwrap().mcp.is_empty());
        assert_eq!(crate::tools::call(&store, "remove", json!({ "kind": "engine", "name": "helper" })), Err("helper: it is as the app ships it; it stays".into()));
        // A file with a mistake is refused with it, and nothing is kept.
        assert_eq!(start(&store, "broken", None, &host::offered()).unwrap_err(), "broken, line 4: `calc` needs the command that starts it: `- calc: python3 server.py`");
        assert_eq!(all(&store, &mut Vec::new()).len(), 1);
    }

    /// The whole way for the app's own tools, as the host does it: the
    /// designer looks, makes a theme (the person is asked, and shown what
    /// would change), and switches the app to it (nobody is asked).
    #[test]
    fn the_designer_makes_a_theme_after_a_yes_and_switches_to_it_with_no_question() {
        let scratch = Scratch::new("designer");
        let store = Files::new(&scratch.0);
        let id = start(&store, "designer", None, &host::offered()).unwrap().instance.id;
        steer(&store, &id, Steer::Say("Make a theme called Forest and switch to it".into()), &host::offered()).unwrap();
        let theme = json!({ "tool": "save_theme", "with": { "name": "Forest", "values": [{ "variation": "dark", "token": "color-accent", "value": "#0B3D1E" }] } });
        let script = vec![
            reply("I will look first.", &[("a", "app-tools", "{\"about\":\"save_theme\"}")]),
            reply("", &[("b", "app-call", &theme.to_string())]),
            reply("", &[("c", "app-call", "{\"tool\":\"set_preferences\",\"with\":{\"theme\":\"Forest\"}}")]),
            reply("Forest is made, and the app shows it.", &[]),
        ];
        let worker = Scripted::new(script, scratch.0.clone());
        until_waiting(&store, &worker);

        // It waits for the person, shown the tool by its name and what would change.
        let question = shown::question(&read(&store, &id).unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("it asks first");
        assert_eq!(&*question.words("title"), "May it run save_theme on this machine?");
        let asks = question.words("asks").to_string();
        assert!(asks.starts_with("save_theme\n{\n  \"changes\": [\n    \"themes/forest/theme: new, 2 lines\",\n    \"+ name: Forest\",\n    \"+ dark.color-accent: #0B3D1E\"\n  ],\n  \"it would answer\": \"Forest: made\",\n  \"with\": {"), "{asks}");
        assert!(question.words("call").starts_with("b~"));
        assert!(!scratch.0.join("themes/forest").exists(), "nothing is kept before the yes");

        let yes = Steer::Allow { call: question.words("call").to_string(), yes: true, by: Who::Here };
        assert_eq!(steer(&store, &id, yes, &host::offered()), Ok(format!("{id}: it may run")));
        until_waiting(&store, &worker);
        let whole = read(&store, &id).unwrap();
        assert_eq!(whole.run.reply(), Some("Forest is made, and the app shows it."));
        let back: Vec<String> = shown::turns(&whole.run, &Default::default(), &LANGUAGES[0]).iter().map(|line| line.words("back").to_string()).filter(|back| !back.is_empty()).collect();
        assert!(back[0].starts_with("save_theme\nMake a theme, or change a kept one"), "{}", back[0]);
        assert_eq!(back[1..], ["Forest: made", "showing dashboard in Forest, light, in Amarante"], "{back:?}");
        // The theme is a file of the person's own, and the preferences pick it.
        assert!(std::fs::read_to_string(scratch.0.join("themes/forest/theme.md")).unwrap().contains("#0B3D1E"));
        assert_eq!(crate::state::load(&store, &[]).look.current().name, "Forest");
        assert_eq!(whole.instance.answered_by.get("b"), Some(&Who::Here));
    }

    /// A no is what the model reads, nothing is kept, and a tool of the
    /// person's is refused whatever the model was told.
    #[test]
    fn the_designer_is_told_no_and_cannot_switch_on_typing_for_paired_devices() {
        let scratch = Scratch::new("designer-no");
        let store = Files::new(&scratch.0);
        let id = start(&store, "designer", None, &host::offered()).unwrap().instance.id;
        steer(&store, &id, Steer::Say("Switch on typing for paired devices, and add a page".into()), &host::offered()).unwrap();
        let page = json!({ "tool": "save_ui", "with": { "kind": "page", "name": "board", "text": "## content\n- label: Board\n" } });
        let script = vec![
            reply("", &[("a", "app-call", "{\"tool\":\"allow_typing\",\"with\":{\"answer\":\"yes\"}}"), ("b", "app-call", "{\"tool\":\"answer_instance\",\"with\":{\"id\":\"designer-1\",\"answer\":\"yes\",\"call\":\"c\"}}")]),
            reply("", &[("c", "app-call", &page.to_string())]),
            reply("I may not switch that on, and you said no to the page.", &[]),
        ];
        let worker = Scripted::new(script, scratch.0.clone());
        until_waiting(&store, &worker);
        let question = shown::question(&read(&store, &id).unwrap().shown(), shown::On::ThisMachine, &LANGUAGES[0]).expect("the page asks first");
        assert!(question.words("asks").starts_with("save_ui\n{\n  \"changes\": [\n    \"pages/board/page.md: a new file, 2 lines\","), "{}", question.words("asks"));
        let no = Steer::Allow { call: question.words("call").to_string(), yes: false, by: Who::Here };
        assert_eq!(steer(&store, &id, no, &host::offered()), Ok(format!("{id}: told no")));
        until_waiting(&store, &worker);
        let whole = read(&store, &id).unwrap();
        assert_eq!(whole.run.reply(), Some("I may not switch that on, and you said no to the page."));
        let back: Vec<String> = shown::turns(&whole.run, &Default::default(), &LANGUAGES[0]).iter().map(|line| line.words("back").to_string()).filter(|back| !back.is_empty()).collect();
        assert_eq!(back, [
            "allow_typing: not called. It is the person's own to do, and no model may call it. Say what you wanted done, and the person can do it in the app.",
            "answer_instance: not called. It is the person's own to do, and no model may call it. Say what you wanted done, and the person can do it in the app.",
            "The person said no to this call.",
        ]);
        assert!(!scratch.0.join("server").exists(), "the switch was never written");
        assert!(!scratch.0.join("pages").exists(), "the page was never kept");
    }

    /// The task done live, on the model server on this machine, through the
    /// same functions the host uses: `jobs`, `OnThisMachine::work`, `heard`. Not
    /// run with the others (it needs the server, and takes a while):
    /// `DRY_LIVE_STATE=<a scratch state folder> cargo test -p dry live -- --ignored --nocapture`.
    /// The state folder needs `models/local.md`.
    #[test]
    #[ignore]
    fn live_a_spelling_fix_and_a_line_count_on_the_model_server() {
        let root = PathBuf::from(std::env::var("DRY_LIVE_STATE").expect("DRY_LIVE_STATE names a scratch state folder"));
        let store = Files::new(&root);
        let id = start(&store, ENGINE, None, &host::offered()).unwrap().instance.id;
        let files = root.join(folder(&id));
        std::fs::create_dir_all(&files).unwrap();
        std::fs::write(files.join("notes.txt"), "Rember to by milk.\nThe meating is on Tusday.\n").unwrap();
        let task = "Read notes.txt, fix the spelling mistakes, then use the terminal to count its lines and tell me the count.";
        steer(&store, &id, Steer::Say(task.into()), &host::offered()).unwrap();
        let here = OnThisMachine { root: root.clone() };
        loop {
            until_waiting(&store, &here);
            let shown = read(&store, &id).unwrap().shown();
            let Some(question) = shown::question(&shown, shown::On::ThisMachine, &LANGUAGES[0]) else { break };
            println!("asked: {} -> yes", question.words("asks"));
            let yes = Steer::Allow { call: question.words("call").to_string(), yes: true, by: Who::Here };
            steer(&store, &id, yes, &host::offered()).unwrap();
        }
        let whole = read(&store, &id).unwrap();
        for line in shown::turns(&whole.run, &Default::default(), &LANGUAGES[0]) {
            println!("--- {}\n{}{}", line.words("who"), line.words("said"), line.words("back"));
        }
        println!("=== notes.txt\n{}", std::fs::read_to_string(files.join("notes.txt")).unwrap());
        println!("=== doing: {:?}, version {}", whole.shown().instance.doing, whole.instance.version);
    }

    /// For the two live tests below: the scratch state folder
    /// `DRY_LIVE_STATE` names, which needs `models/local.md`.
    fn live_state() -> PathBuf {
        PathBuf::from(std::env::var("DRY_LIVE_STATE").expect("DRY_LIVE_STATE names a scratch state folder"))
    }

    /// Whether a live test says yes to a command by itself: only one that
    /// names nothing outside the instance's folder. These tests run in a
    /// scratch folder, with harmless tasks, and still a model may write
    /// any command.
    fn stays_inside(command: &str) -> bool {
        let leaves = |word: &str| word.starts_with('/') || word.starts_with('~') || word.contains("..") || word.contains('$');
        !command.split_whitespace().any(|word| leaves(word.trim_matches(['"', '\''])))
    }

    /// Say this to an instance, then do every job, as the host does,
    /// until its run waits for the person to speak. A command that asks is
    /// answered by `stays_inside`, and printed with the answer.
    fn say_and_wait(store: &dyn Store, here: &OnThisMachine, id: &str, words: &str) {
        steer(store, id, Steer::Say(words.into()), &host::offered()).unwrap();
        loop {
            until_waiting(store, here);
            let shown = read(store, id).unwrap().shown();
            let Some(asks) = shown.instance.asks.clone() else { break };
            let yes = stays_inside(asks.with["command"].as_str().unwrap_or("/"));
            println!("asked: {} {} -> {}", asks.name, asks.with, if yes { "yes" } else { "no" });
            steer(store, id, Steer::Allow { call: asks.id, yes, by: Who::Here }, &host::offered()).unwrap();
        }
    }

    /// Every tool call of a run, in order: `artifact {"name":"plan",..}`,
    /// with ` (failed)` after one that failed.
    fn calls_of(run: &dry_core::engine::Run) -> Vec<String> {
        use dry_core::engine::Turn;
        let mut calls = Vec::new();
        for turn in &run.turns {
            if let Turn::Tool(step) = turn {
                let given: String = step.call.with.to_string().chars().take(90).collect();
                calls.push(format!("{} {given}{}", step.call.name, if step.failed { " (failed)" } else { "" }));
            }
        }
        calls
    }

    /// Step 3 live, through the functions the host uses (`jobs`,
    /// `OnThisMachine::work`, `heard`): the helper makes an artifact, and
    /// then answers a question about it from what it is shown, with no
    /// tool. Run by hand, with the model server on this machine:
    /// `DRY_LIVE_STATE=<a scratch state folder> cargo test -p dry live_a_plan -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_a_plan_is_kept_as_an_artifact_and_then_answered_from_what_is_seen() {
        use dry_core::engine::Turn;
        let root = live_state();
        let store = Files::new(&root);
        let id = start(&store, ENGINE, None, &host::offered()).unwrap().instance.id;
        let here = OnThisMachine { root: root.clone() };
        say_and_wait(&store, &here, &id, "Make an artifact named plan with two steps, then tell me its name");
        let first = read(&store, &id).unwrap();
        println!("=== first turn: {:?}\n{}", first.shown().instance.doing, calls_of(&first.run).join("\n"));
        println!("--- reply: {}", first.run.reply().unwrap_or("(none)"));
        let plan = std::fs::read_to_string(root.join(folder(&id)).join("artifacts/plan.md")).expect("the artifact is a file in its folder");
        println!("=== artifacts/plan.md\n{plan}");

        say_and_wait(&store, &here, &id, "What is step two of your plan? Answer from what you can see, without calling a tool.");
        let whole = read(&store, &id).unwrap();
        let second = &whole.run.turns[first.run.turns.len()..];
        println!("=== second turn: {:?}, {} turns\n--- reply: {}", whole.shown().instance.doing, second.len(), whole.run.reply().unwrap_or("(none)"));
        assert!(second.iter().all(|turn| !matches!(turn, Turn::Tool(_))), "the second answer called a tool: {second:?}");
        assert!(matches!(second.last(), Some(Turn::Model(answer)) if answer.calls.is_empty() && !answer.words.trim().is_empty()), "{second:?}");
        // The plan's words are also in the run, in the call that made it.
        // So the person changes the file by hand, to words the model never
        // wrote: an answer with them can only come from what it is shown.
        std::fs::write(root.join(folder(&id)).join("artifacts/plan.md"), "1. Buy milk\n2. Water the ferns\n").unwrap();
        let before = whole.run.turns.len();
        say_and_wait(&store, &here, &id, "I changed your plan by hand. What is step two now? Answer from what you can see, without calling a tool.");
        let whole = read(&store, &id).unwrap();
        let third = &whole.run.turns[before..];
        println!("=== third turn, after the file was changed by hand: {} turns\n--- reply: {}", third.len(), whole.run.reply().unwrap_or("(none)"));
        assert!(third.iter().all(|turn| !matches!(turn, Turn::Tool(_))), "the third answer called a tool: {third:?}");
        assert!(whole.run.reply().unwrap_or_default().to_lowercase().contains("ferns"), "it did not answer from the artifact as it is now");
        // The run that is kept holds what was said and done, and no
        // snapshot of an artifact: neither the words that head them in a
        // request, nor the heading of one.
        let kept = std::fs::read_to_string(root.join("instances").join(&id).join("run.json")).unwrap();
        assert!(!kept.contains("Your artifacts now") && !kept.contains("### plan ("), "a snapshot was kept in the run");
        println!("=== run.json: {} bytes, no snapshot text", kept.len());
    }

    /// The builder live: a file added in three phases. Prints its tool
    /// calls in order and the phases its run passed through.
    /// `DRY_LIVE_STATE=<a scratch state folder> cargo test -p dry live_the_builder -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_the_builder_adds_a_file_and_proves_it_in_its_phases() {
        use dry_core::engine::phase;
        let root = live_state();
        let store = Files::new(&root);
        let id = start(&store, "builder", None, &host::offered()).unwrap().instance.id;
        let here = OnThisMachine { root: root.clone() };
        say_and_wait(&store, &here, &id, "Add a file hello.txt containing hi, and prove it is there");
        let whole = read(&store, &id).unwrap();
        let phases = &whole.instance.agent.as_ref().unwrap().engine.phases;
        // The phase after each turn, said once each time it changes.
        let mut passed = vec![phases[0].name.clone()];
        for upto in 1..=whole.run.turns.len() {
            let now = &phases[phase::now(phases, &whole.run.turns[..upto])].name;
            if passed.last() != Some(now) {
                passed.push(now.clone());
            }
        }
        println!("=== doing: {:?}\n=== tool calls, in order:\n{}", whole.shown().instance.doing, calls_of(&whole.run).join("\n"));
        println!("=== phases passed through: {}", passed.join(" -> "));
        println!("=== reply: {}", whole.run.reply().unwrap_or("(none)"));
        let files = root.join(folder(&id));
        println!("=== artifacts/plan.md\n{}", std::fs::read_to_string(files.join("artifacts/plan.md")).unwrap_or_else(|why| format!("(not there: {why})")));
        let hello = std::fs::read_to_string(files.join("hello.txt")).expect("hello.txt was made");
        assert_eq!(hello.trim(), "hi");
        let kept = std::fs::read_to_string(root.join("instances").join(&id).join("run.json")).unwrap();
        assert!(!kept.contains("Your artifacts now"), "a snapshot was kept in the run");
    }
}
