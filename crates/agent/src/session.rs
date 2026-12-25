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

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dry_core::engine::wire::Growing;
use dry_core::engine::wire::session::{Came, Following, SERVER};
use dry_core::engine::{Endpoint, Request, split};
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
/// How long the reason of one that ended is waited for.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// The most a request to the server here may be, and one line of its head.
const MOST_ASKED: usize = 16 * 1024 * 1024;
const MOST_HEAD: u64 = 64 * 1024;

/// Every session that waits for its calls, by its run.
static OPEN: Mutex<BTreeMap<String, Open>> = Mutex::new(BTreeMap::new());

// (A lock is "poisoned" when a thread crashed while holding it. What is
// kept here is whole after each change, so it is used as it is.)
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ask the program `endpoint` names, in the session of the run `id`.
/// `program` is its file, as it was found on this computer.
pub fn ask(id: &str, program: &Path, endpoint: &Endpoint, request: &Request, stop: &Stop, grows: &mut dyn FnMut(&Growing)) -> Result<Reply, String> {
    let waiting = held(&OPEN).remove(id);
    // (`filter`: one that waits for something else is dropped, which ends it.)
    let mut open = match waiting.filter(|open| open.waits_for(&request.body)) {
        Some(open) => {
            open.desk.answer(&request.body);
            open
        }
        None => Open::start(program, endpoint, &request.body)?,
    };
    let (body, goes_on) = open.listen(stop, grows)?;
    if goes_on {
        held(&OPEN).insert(id.to_string(), open);
    }
    Ok(Reply { status: 200, body: body.to_string() })
}

/// End the session of one run: it was stopped. Says whether there was one.
pub fn end(id: &str) -> bool {
    let open = held(&OPEN).remove(id);
    open.is_some()
}

/// End them all: when this program quits.
pub fn end_all() {
    let all = std::mem::take(&mut *held(&OPEN));
    drop(all);
}

/// A program at work in its session. Dropped, it is ended.
struct Open {
    name: String,
    child: Child,
    lines: Receiver<String>,
    errors: Arc<Mutex<String>>,
    /// Says nothing, and ends once all it wrote of its errors is in `errors`.
    errors_read: Receiver<()>,
    following: Following,
    desk: Arc<Desk>,
    /// The calls of its last answer, each its name and what it is given.
    calls: Vec<(String, Value)>,
    /// What it was started with: when that changes, so does the session.
    given: (Value, Value),
    folder: PathBuf,
}

impl Open {
    fn start(program: &Path, endpoint: &Endpoint, body: &Value) -> Result<Open, String> {
        let name = endpoint.name.clone();
        let what = endpoint.program.as_ref().ok_or_else(|| format!("{name}: no program to start."))?;
        let failed = |why: String| format!("{name}: its session was not started: {why}.");
        let key = new_key().map_err(|problem| failed(problem.to_string()))?;
        let desk = Desk::open(&body["tools"], key.clone()).map_err(|problem| failed(problem.to_string()))?;
        let folder = std::env::temp_dir().join(format!("dry-session-{}-{}", std::process::id(), &key[..12]));
        std::fs::create_dir(&folder).map_err(|problem| failed(problem.to_string()))?;
        // (Beside the folder it starts in, so that is empty.)
        let (work, instructions) = (folder.join("work"), folder.join("instructions.md"));
        let made = std::fs::create_dir(&work).and_then(|()| std::fs::write(&instructions, body["instructions"].as_str().unwrap_or_default()));
        let given = |argument: String| argument.replace("{address}", &desk.address).replace("{instructions}", &instructions.to_string_lossy());
        let mut command = Command::new(program);
        command.args(split(&what.session).into_iter().map(given)).current_dir(&work).env("DRY_TOOLS_KEY", &key);
        for variable in what.without.split_whitespace() {
            command.env_remove(variable);
        }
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
        std::thread::spawn(move || input.map(|mut input| input.write_all(said.as_bytes())));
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
        let (reads, errors_read) = channel::<()>();
        std::thread::spawn(move || {
            let _reads = reads;
            for line in BufReader::new(errors_out?).lines() {
                let mut told = held(&told);
                if told.len() < MOST_OF_ITS_ERRORS {
                    told.push_str(&line.ok()?);
                    told.push('\n');
                }
            }
            Some(())
        });
        let given = (body["instructions"].clone(), body["tools"].clone());
        Ok(Open { name, child, lines, errors, errors_read, following: Following::default(), desk, calls: Vec::new(), given, folder })
    }

    /// Whether the run has done just the calls this session waits for, and
    /// its instructions and tools are still those it was started with.
    fn waits_for(&self, body: &Value) -> bool {
        let done = body["results"].as_array().map(Vec::as_slice).unwrap_or_default();
        let same = done.len() == self.calls.len() && done.iter().zip(&self.calls).all(|(done, (name, with))| done["name"] == name.as_str() && &done["with"] == with);
        same && !done.is_empty() && self.given == (body["instructions"].clone(), body["tools"].clone())
    }

    /// Follow it to its next calls or its reply: the answer, and whether it
    /// goes on after it.
    fn listen(&mut self, stop: &Stop, grows: &mut dyn FnMut(&Growing)) -> Result<(Value, bool), String> {
        loop {
            if stop.stopped() {
                return Err(format!("{}: its session was stopped.", self.name));
            }
            let line = match self.lines.recv_timeout(LOOK_EVERY) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(self.ended()),
            };
            match self.following.line(&line) {
                Came::Nothing => {}
                Came::Grew => grows(self.following.growing()),
                Came::Calls(body) => {
                    let calls = body["calls"].as_array().map(Vec::as_slice).unwrap_or_default();
                    // (Named as the server here names them.)
                    self.calls = calls.iter().map(|call| (call["name"].as_str().unwrap_or_default().replacen('.', "__", 1), call["with"].clone())).collect();
                    return Ok((body, true));
                }
                Came::Replied(body) => return Ok((body, false)),
                Came::Failed(why) => return Err(format!("{} ended its session: {why}", self.name)),
            }
        }
    }

    /// It ended, and never said it had replied.
    fn ended(&mut self) -> String {
        let how = self.child.wait().ok().and_then(|status| status.code()).map_or("a signal".to_string(), |code| format!("exit {code}"));
        // (Its last words may still be on their way; one it started may hold them open for ever.)
        let _ = self.errors_read.recv_timeout(LAST_WORDS);
        let errors = held(&self.errors);
        let said: String = errors.trim().chars().take(MOST_OF_ITS_ERRORS).collect();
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
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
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
            let outcome = Outcome { content: vec![Part::Text(back["words"].as_str().unwrap_or_default().to_string())], failed: back["failed"] == true };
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
    use dry_core::engine::{Agent, Call, Heard, Run, Want};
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
        let process = held(&OPEN)[id].child.id();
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
        let first = held(&OPEN)[id].child.id();
        ask(id, &player.0, &agent.endpoint, &asked(&agent, &run), &Stop::new(), &mut |_| {}).unwrap();
        assert_ne!(held(&OPEN)[id].child.id(), first);
        assert!(end(id) && !end(id));
    }

    #[test]
    fn a_stop_or_an_end_without_a_reply_is_a_sentence() {
        let agent = agent();
        let run = agent.hear(&Run::new("helper"), Heard::Said("Go".into())).unwrap();
        let of = |player: &Player, stop: &Stop| ask("session-ends", &player.0, &agent.endpoint, &asked(&agent, &run), stop, &mut |_| {}).unwrap_err();
        assert_eq!(of(&Player::new("dies", "#!/bin/sh\necho not signed in >&2; exit 3\n"), &Stop::new()), "plays ended its session with exit 3: not signed in");
        let stop = Stop::new();
        stop.stop();
        assert_eq!(of(&Player::new("stops", "#!/bin/sh\nsleep 30\n"), &stop), "plays: its session was stopped.");
    }
}
