//! MCP, with the program itself, both ways.
//!
//! ```text
//!   as a server   this test ── JSON lines ──► `dry mcp` (a child) ──► the host of a folder of its own
//!                 initialize, tools/list, then start_session, send, wait, read on a real shell
//!
//!   as a client   `dry new --engine adder --say …` ──► the host ──► the question about its MCP server
//!                 ──► `dry call answer_instance` ──► the server starts (python3, the test server)
//!                 ──► a model server in this test answers with a call of calc.add ──► 5555
//!                 `dry stop` ends the server; `dry quit` leaves none running
//! ```
//!
//! The shell is real, the test MCP server is a real process, and every
//! request to the host is real. Only the model is this test's: a server
//! on 127.0.0.1 that answers with what the test wrote.

// A computer's only: a browser page and a phone have no command line.
#![cfg(not(any(target_family = "wasm", target_os = "ios")))]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The program built for this test run.
const DRY: &str = env!("CARGO_BIN_EXE_dry");

/// The test MCP server (python3, its standard library).
const CALC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../agent/tests/fixtures/mcp_calc.py");

/// A folder for one test. Dropped, the host that runs there is ended and
/// the folder removed.
struct Folder {
    path: PathBuf,
}

impl Folder {
    fn new(test: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("dry-mcp-test-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder { path: std::fs::canonicalize(&path).unwrap() }
    }

    fn host_pid(&self) -> Option<u64> {
        let written: Value = serde_json::from_slice(&std::fs::read(self.path.join("state/host.json")).ok()?).ok()?;
        written["pid"].as_u64()
    }

    fn token(&self) -> Option<String> {
        let written: Value = serde_json::from_slice(&std::fs::read(self.path.join("state/host.json")).ok()?).ok()?;
        written["token"].as_str().map(str::to_string)
    }

    /// Run the program in this folder with these words, and wait for it:
    /// its exit code, and what it printed on stdout and stderr.
    fn dry(&self, words: &[&str]) -> (Option<i32>, String, String) {
        let output = Command::new(DRY).envs(dry_agent::shell::of_a_test()).args(words).current_dir(&self.path).stdin(Stdio::null()).output().unwrap();
        (output.status.code(), String::from_utf8_lossy(&output.stdout).to_string(), String::from_utf8_lossy(&output.stderr).to_string())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if let Some(pid) = self.host_pid() {
            // Asked first, so it closes what it runs; then ended whatever it said.
            let _ = Command::new(DRY).envs(dry_agent::shell::of_a_test()).arg("quit").current_dir(&self.path).stdin(Stdio::null()).output();
            let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).stderr(Stdio::null()).status();
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// `dry mcp` as a child, spoken to a line at a time.
struct Served {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
    /// Every line it wrote, as it wrote it.
    wrote: Vec<String>,
}

impl Served {
    /// Start `dry mcp --in <folder>` from another folder, as an agent's
    /// program starts its servers from a folder of its own.
    fn start(folder: &Folder) -> Served {
        let mut child = Command::new(DRY).envs(dry_agent::shell::of_a_test()).args(["mcp", "--in", folder.path.to_str().unwrap()]).current_dir(std::env::temp_dir()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Served { child, input, output, next: 1, wrote: Vec::new() }
    }

    /// Write one line, as it is.
    fn tell(&mut self, line: &str) {
        writeln!(self.input, "{line}").unwrap();
        self.input.flush().unwrap();
    }

    /// Read the next line it wrote, as JSON.
    fn hear(&mut self) -> Value {
        let mut line = String::new();
        assert!(self.output.read_line(&mut line).unwrap() > 0, "`dry mcp` ended");
        self.wrote.push(line.clone());
        serde_json::from_str(&line).unwrap_or_else(|problem| panic!("stdout carried a line that is not JSON ({problem}): {line}"))
    }

    /// Send a request and give its answer.
    fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.tell(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string());
        let answer = self.hear();
        assert_eq!(answer["id"], json!(id), "{answer}");
        answer
    }

    /// Call a tool: what it said, and whether it failed.
    fn call(&mut self, tool: &str, with: Value) -> (String, bool) {
        let answer = self.ask("tools/call", json!({ "name": tool, "arguments": with }));
        let result = &answer["result"];
        assert!(result.is_object(), "{tool}: {answer}");
        (result["content"][0]["text"].as_str().unwrap_or_default().to_string(), result["isError"].as_bool().unwrap())
    }

    /// Close its input, and give its exit code and what it wrote to stderr.
    fn end(mut self) -> (Option<i32>, String, Vec<String>) {
        drop(self.input);
        let mut errors = String::new();
        self.child.stderr.take().unwrap().read_to_string(&mut errors).unwrap();
        (self.child.wait().unwrap().code(), errors, self.wrote)
    }
}

/// Whether a process is there. (`kill -0`: only asks.)
fn is_there(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_agent_drives_a_real_shell_through_dry_mcp() {
    let folder = Folder::new("server");
    let mut served = Served::start(&folder);

    // The greeting: the version asked for is one dry speaks, so it is answered with it.
    let greeted = served.ask("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": { "roots": {} }, "clientInfo": { "name": "claude-code", "version": "2.1.346" } }));
    assert_eq!(greeted["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(greeted["result"]["capabilities"], json!({ "tools": {} }));
    assert_eq!(greeted["result"]["serverInfo"]["name"], "dry");
    assert!(greeted["result"]["instructions"].as_str().unwrap().contains("start_session, then send the command, then wait"));
    served.tell(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());

    // The list is the contract: these eleven, in this order, and nothing that changes what the person set up.
    let listed = served.ask("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["start_session", "list", "send", "key", "read", "wait", "stop", "start_instance", "save", "set", "remove"]);
    for left_out in ["quit", "rm", "remove_session", "call", "serve", "pair", "pair_device", "forget_device", "save_model", "keep_model", "answer_instance", "allow_typing", "allow_starting", "allow_answering", "set_agents_work"] {
        assert!(!names.contains(&left_out), "{left_out} is offered");
        assert!(served.ask("tools/call", json!({ "name": left_out, "arguments": {} }))["error"]["message"].as_str().unwrap().starts_with(&format!("Unknown tool: {left_out}.")));
    }
    for tool in tools {
        assert!(tool["description"].as_str().unwrap().len() > 100 && tool["inputSchema"]["type"] == "object", "{tool}");
    }

    // With no host, a tool that only looks refuses, as `dry ls` does.
    let (said, failed) = served.call("list", json!({}));
    assert!(failed && said.starts_with("No host runs the state in state."), "{said}");
    assert!(folder.host_pid().is_none());

    // A tool that makes something starts a host, as `dry new` does, and says so after its result.
    let (said, failed) = served.call("start_session", json!({ "kind": "shell", "folder": folder.path.to_str().unwrap() }));
    assert!(!failed, "{said}");
    let mut lines = said.lines();
    let id = lines.next().unwrap().to_string();
    assert_eq!(id, "shell-1");
    assert!(lines.next().unwrap().starts_with("dry: no host ran the state in state, so one was started in the background"), "{said}");
    assert!(folder.host_pid().is_some());

    // Type a command, wait for its output, read the screen.
    assert_eq!(served.call("send", json!({ "id": id, "text": "echo it-is-$((40+2))" })), ("Typed.".to_string(), false));
    assert_eq!(served.call("wait", json!({ "id": id, "until": "text", "text": "it-is-42", "seconds": 20 })), ("shell-1 shows it-is-42.".to_string(), false));
    let (screen, failed) = served.call("read", json!({ "id": id }));
    assert!(!failed && screen.lines().any(|line| line.trim_end() == "it-is-42"), "{screen}");
    let (last, _) = served.call("read", json!({ "id": id, "lines": 1 }));
    assert_eq!(last.lines().count(), 1, "{last}");

    // A key interrupts what runs, and the list shows the session running.
    assert_eq!(served.call("send", json!({ "id": id, "text": "echo started-$((2+3)); sleep 300" })), ("Typed.".to_string(), false));
    assert!(!served.call("wait", json!({ "id": id, "until": "text", "text": "started-5", "seconds": 20 })).1, "the sleep runs");
    assert_eq!(served.call("key", json!({ "id": id, "keys": ["ctrl-c"] })), ("Typed.".to_string(), false));
    assert_eq!(served.call("send", json!({ "id": id, "text": "echo after-$((1+1))" })), ("Typed.".to_string(), false));
    assert!(!served.call("wait", json!({ "id": id, "until": "text", "text": "after-2", "seconds": 20 })).1);
    let (listed, failed) = served.call("list", json!({}));
    assert!(!failed && listed.lines().any(|line| line.starts_with("shell-1  shell  running")), "{listed}");

    // What the app keeps: listed, read, and set where the person lets a model; what asks is not done, for nobody can be asked.
    let (pages, failed) = served.call("list", json!({ "kind": "page" }));
    assert!(!failed && pages.contains("dashboard, "), "{pages}");
    assert!(served.call("read", json!({ "address": "page/home" })).0.contains("## content"));
    assert_eq!(served.call("set", json!({ "address": "preference/saving", "value": "on" })).1, false);
    assert_eq!(served.call("read", json!({ "address": "preference/saving" })), ("on".to_string(), false));
    let page = json!({ "kind": "page", "name": "notes", "text": "## content\n- label: Notes\n" });
    let (said, failed) = served.call("save", page.clone());
    assert!(failed && said.contains("The person is asked before this (`change page`), and nobody can be asked here"), "{said}");
    assert!(served.call("read", json!({ "address": "page/notes" })).1, "nothing was kept");
    assert_eq!(folder.dry(&["call", "set_mark", "{\"tool\":\"change page\",\"mark\":\"freely\"}"]).0, Some(0));
    assert_eq!(served.call("save", page), ("added page notes: it shows in the page list".to_string(), false));

    // What cannot be done is a failed result with the reason, and the server goes on.
    let (said, failed) = served.call("read", json!({ "id": "shell-9" }));
    assert_eq!((said.as_str(), failed), ("shell-9: no session and no instance by that id", true));
    let (said, failed) = served.call("wait", json!({ "id": id, "until": "text", "text": "never-shown", "seconds": 0.3 }));
    assert_eq!((said.as_str(), failed), ("shell-1 did not show `never-shown` within 0.3 seconds.", true));
    let (said, failed) = served.call("send", json!({ "id": id }));
    assert_eq!((said.as_str(), failed), ("send: it needs text. It takes id, text, no_return.", true));

    // Stop ends the program, and a wait for its end says how.
    assert_eq!(served.call("stop", json!({ "id": id })), ("shell-1: stopped".to_string(), false));
    let (ended, failed) = served.call("wait", json!({ "id": id, "until": "ended", "seconds": 10 }));
    assert!(!failed && ended.starts_with("shell-1 ended: "), "{ended}");

    // Its input ends: it ends, with nothing on stderr; stdout carried the protocol only, and never the host's token.
    let token = folder.token().expect("a host runs");
    let (code, errors, wrote) = served.end();
    assert_eq!((code, errors.as_str()), (Some(0), ""));
    assert!(wrote.iter().all(|line| serde_json::from_str::<Value>(line).is_ok_and(|message| message["jsonrpc"] == "2.0")));
    assert!(wrote.iter().all(|line| !line.contains(&token)), "the host's token was printed");
}

#[test]
fn the_settings_to_add_are_printed_and_a_folder_that_is_not_there_is_refused() {
    let folder = Folder::new("config");
    let (code, out, _) = folder.dry(&["mcp", "--config"]);
    assert_eq!(code, Some(0));
    let here = folder.path.to_str().unwrap();
    assert!(out.contains(&format!("claude mcp add dry -- \"{DRY}\" mcp --in \"{here}\"")), "{out}");
    assert!(out.contains("[mcp_servers.dry]") && out.contains(&format!("args = [\"mcp\", \"--in\", \"{here}\"]")), "{out}");
    assert!(!folder.path.join("state").exists(), "printing starts nothing and writes nothing");
    let (code, out, err) = folder.dry(&["mcp", "--in", "/nonexistent/dry-mcp"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.starts_with("dry mcp: --in /nonexistent/dry-mcp: the folder cannot be entered"), "{err}");
    let (code, _, err) = folder.dry(&["mcp", "extra"]);
    assert_eq!(code, Some(1));
    assert!(err.starts_with("dry mcp: `extra` is a word too many."), "{err}");
    assert!(folder.dry(&["help", "mcp"]).1.starts_with("usage: dry mcp [--in <folder>] [--config]"));
}

/// A model server for a whole run: each request is answered with the next
/// of `replies` (a chat body, whole), and every request's body is given
/// back as it was sent.
fn model_server(replies: Vec<Value>) -> (String, std::thread::JoinHandle<Vec<Value>>) {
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
fn chat(words: &str, calls: &[(&str, &str, Value)]) -> Value {
    let calls: Vec<Value> = calls.iter().map(|(id, name, with)| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with.to_string() } })).collect();
    json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] })
}

/// The whole way with the program: an engine file names a server, the
/// instance asks before it starts, the model's call is routed to it, and
/// neither a stopped instance nor a host that quit leaves it running.
#[test]
fn an_instance_calls_its_mcp_servers_tool_and_no_server_outlives_its_instance_or_the_host() {
    let folder = Folder::new("client");
    // (The model calls the tool by the name it was sent.)
    let add = |a: u64, b: u64| [("a", "calc__add", json!({ "a": a, "b": b }))];
    let (address, serving) = model_server(vec![chat("", &add(1234, 4321)), chat("It is 5555.", &[]), chat("", &add(1, 1)), chat("It is 2.", &[])]);
    std::fs::create_dir_all(folder.path.join("state/models")).unwrap();
    std::fs::create_dir_all(folder.path.join("state/engines")).unwrap();
    std::fs::write(folder.path.join("state/models/local.md"), format!("The test's model.\n\n## endpoint\n- api: chat\n- address: {address}\n- model: small\n")).unwrap();
    let engine = format!("Adds numbers with a server's tool.\n\n## mcp\n- calc: /usr/bin/python3 '{CALC}' --pid-file calc.pid\n  - tools: add\n\n## instructions\nYou add numbers with calc.add.\n");
    std::fs::write(folder.path.join("state/engines/adder.md"), engine).unwrap();
    let pid_file = folder.path.join("state/folders/adder-1/calc.pid");
    let server_pid = || std::fs::read_to_string(&pid_file).unwrap_or_default().trim().to_string();

    let (code, id, err) = folder.dry(&["new", "--engine", "adder", "--say", "What is 1234 + 4321? Use the calc tool."]);
    assert_eq!((code, id.trim()), (Some(0), "adder-1"), "{err}");
    // It asks before the server starts: the question shows the exact command.
    let mut asked = Value::Null;
    until("the instance asks about its server", || {
        asked = serde_json::from_str(&folder.dry(&["read", "adder-1", "--json"]).1).unwrap_or_default();
        asked["instance"]["asks"].is_object()
    });
    let asks = &asked["instance"]["asks"];
    assert_eq!(asks["name"], "mcp-server");
    assert_eq!(asks["with"], json!({ "name": "calc", "command": format!("/usr/bin/python3 '{CALC}' --pid-file calc.pid") }));
    assert!(!pid_file.exists(), "nothing runs before the yes");
    assert!(folder.dry(&["ls"]).1.contains("adder-1  adder  asking"), "{}", folder.dry(&["ls"]).1);

    // The answer is given with the tool the app already has for a command's question.
    let answer = json!({ "id": "adder-1", "answer": "yes", "call": asks["id"] }).to_string();
    let (code, said, err) = folder.dry(&["call", "answer_instance", &answer]);
    assert_eq!((code, said.trim()), (Some(0), "adder-1: it may run"), "{err}");
    let (code, reply, err) = folder.dry(&["wait", "adder-1", "--reply", "--seconds", "30"]);
    assert_eq!((code, reply.trim()), (Some(0), "It is 5555."), "{err}");
    let run = folder.dry(&["read", "adder-1"]).1;
    assert!(run.contains("adder calls calc.add {\"a\":1234,\"b\":4321}\ncalc.add: 5555\nadder: It is 5555."), "{run}");
    let first = server_pid();
    assert!(is_there(&first), "the server runs while its instance may need it");
    let listed = folder.dry(&["call", "list_mcp", "{\"id\":\"adder-1\"}"]).1;
    // (The process it names is the one the machine started: the shell that runs the command, or the server itself.)
    assert!(listed.contains("  runs: yes, process "), "{listed}");
    assert!(listed.contains("  tools: calc.add, calc.echo, calc.fail, calc.die, calc.env"), "{listed}");

    // The instance is stopped: its server is ended with it.
    assert_eq!(folder.dry(&["stop", "adder-1"]).0, Some(0));
    until("the server ended with its instance", || !is_there(&first));
    // Told something more, it needs the server again: started again, and nobody is asked a second time.
    std::fs::remove_file(&pid_file).unwrap();
    assert_eq!(folder.dry(&["send", "adder-1", "And 1 + 1?"]).0, Some(0));
    let (code, reply, err) = folder.dry(&["wait", "adder-1", "--reply", "--seconds", "30"]);
    assert_eq!((code, reply.trim()), (Some(0), "It is 2."), "{err}");
    let second = server_pid();
    assert!(second != first && is_there(&second));

    // The model was sent the one tool the file names, each time, and the tool's result.
    let sent = serving.join().unwrap();
    for request in &sent {
        let names: Vec<&str> = request["tools"].as_array().unwrap().iter().map(|tool| tool["function"]["name"].as_str().unwrap()).collect();
        // (On the wire the dot of `calc.add` is two underscores: core's `wire/names.rs`.)
        assert_eq!(names, ["calc__add"]);
    }
    assert_eq!(sent[1]["messages"].as_array().unwrap().last().unwrap()["content"], "5555");

    // The host quits: no server is left behind.
    assert_eq!(folder.dry(&["quit"]).0, Some(0));
    until("the server ended with the host", || !is_there(&second));
}
