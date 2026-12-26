//! own.rs: the tools of the person's own (`chat::own`: a file each) as this computer runs them.
//!
//! ```text
//!   usage() (an agent) · app.run-tool (an engine) · Look now (the dashboard)
//!        │
//!        ▼
//!   Ready::of: the file as it is now, and what it is given ─► may it run? ─┬─ the person let this very file run ─► run
//!        (`tools/model.rs`)                                                └─ else they are shown the command, whole
//!   run ─┬─ runs:   sh, in a folder of the tool's own, what it is given as variables, its group ended with the wait
//!        └─ server: an MCP server for whoever calls, kept while they work and ended with them (`end`)
//! ```
//!
//! The person's yes is kept with a mark of the file, so one that was changed since is asked about anew. What a tool
//! that is shown said last is kept in memory alone.

use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
use std::time::Duration;

use chat::own::{Asking, Own, every, own};
use chrono::{DateTime, Local};
use dry_core::Record;
use dry_core::ui::{Language, word};
use serde_json::{Value, json};

use crate::store::Store;

/// The tool that runs one: its mark in `may.rs` is the mark of them all.
pub const RUN: &str = "run_tool";
/// Which files the person said yes to, by the tools' names.
const LET_RUN: &str = "tools-allowed.json";

/// One that is to run, with all it needs: made where the state is at hand, run where it holds nobody up.
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub struct Ready {
    own: Own,
    given: Vec<(String, String)>,
    /// Of a server: which of its tools, and what that is given.
    call: Option<(String, Value)>,
    #[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
    folder: Option<std::path::PathBuf>,
}

impl Ready {
    /// `with`: the tool's name in `tool`, and in `with` what it is given.
    pub fn of(store: &dyn Store, with: &Value) -> Result<Ready, String> {
        let name = with["tool"].as_str().map(str::trim).unwrap_or_default();
        let own = own(store.agents()?.as_ref(), name).map_err(|problem| problem.to_string())?;
        // (A tool of the app's takes its values as text: a page's button writes them so.)
        let given = match &with["with"] {
            Value::String(text) if text.trim().is_empty() => Value::Null,
            Value::String(text) => serde_json::from_str(text).map_err(|problem| format!("{name}: what it is given is one JSON object: {problem}"))?,
            other => other.clone(),
        };
        #[cfg(target_family = "wasm")]
        let folder = None;
        #[cfg(not(target_family = "wasm"))]
        let folder = store.state_folder().map(|state| state.join("own-tools").join(name));
        if own.server.is_empty() {
            return Ok(Ready { given: own.given(&given)?, own, call: None, folder });
        }
        let call = given["call"].as_str().map(str::trim).filter(|call| !call.is_empty());
        if let Some(call) = call.filter(|call| !own.offers(call)) {
            return Err(format!("{name}: `{call}` is not among those its file lets be used ({})", own.tools.join(", ")));
        }
        let call = call.map(|call| (call.to_string(), if given["with"].is_null() { json!({}) } else { given["with"].clone() }));
        Ok(Ready { own, given: Vec::new(), call, folder })
    }

    /// What the person is shown before it runs. `with`: the call as it is made.
    pub fn shown(&self, with: &Value) -> Value {
        let mut shown = json!({ "does": self.own.description });
        match self.own.server.is_empty() {
            true => shown["it runs"] = json!(self.own.runs),
            false => shown["it starts"] = json!(self.own.server),
        }
        shown["with"] = with.clone();
        if !self.own.passes.is_empty() {
            shown["it is given"] = json!(self.own.passes);
        }
        if self.own.asks == Asking::Once {
            shown["a yes"] = json!("lets it run from now on, until its file is changed");
        }
        shown
    }

    /// What tells this file from another by its name.
    pub fn mark(&self) -> String {
        crate::state::change_id(&serde_json::to_string(&self.own).unwrap_or_default())
    }

    pub fn is_let_run(&self, store: &dyn Store) -> bool {
        let_run(store).get(&self.own.name) == Some(&self.mark())
    }

    /// The person said yes, or pressed it themself.
    pub fn let_run(&self, store: &dyn Store) -> Result<(), String> {
        if self.own.asks == Asking::Always || self.is_let_run(store) {
            return Ok(());
        }
        let mut every = let_run(store);
        every.insert(self.own.name.clone(), self.mark());
        store.write_bytes(LET_RUN, json!(every).to_string().as_bytes())
    }

    /// Runs it to its end, or until `stop` is set. `by`: who called it, whose servers it may go on with.
    #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
    pub fn run(&self, by: &str, stop: &Arc<AtomicBool>) -> Result<String, String> {
        let folder = self.folder.as_ref().ok_or_else(|| format!("{}: this state is in no folder, so there is none for it to run in", self.own.name))?;
        std::fs::create_dir_all(folder).map_err(|problem| format!("{}: {problem}", folder.display()))?;
        let stop = dry_agent::Stop::by(stop.clone());
        let came = match self.own.server.is_empty() {
            true => {
                let (words, ended) = dry_agent::terminal::run_with(folder, &self.own.runs, &self.given, &self.own.passes, &stop)?;
                if ended.worked() { Ok(words) } else { Err(format!("{words}{}", ended.line())) }
            }
            false => served::ask(&self.own, self.call.as_ref(), by, folder, stop),
        };
        if self.own.is_shown() && self.given.iter().all(|(_, value)| value.is_empty()) {
            said().insert(self.own.name.clone(), Said { words: came.clone(), at: Local::now(), mark: self.mark(), is_looking: false });
        }
        came
    }

    #[cfg(any(target_family = "wasm", target_os = "ios"))]
    pub fn run(&self, _by: &str, _stop: &Arc<AtomicBool>) -> Result<String, String> {
        Err(format!("{}: it runs a program, which only a computer can", self.own.name))
    }
}

fn let_run(store: &dyn Store) -> BTreeMap<String, String> {
    let kept = store.read_bytes(LET_RUN).ok().flatten();
    kept.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

// ── Those that stand on the dashboard ────────────────────────────────────

#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
struct Said {
    words: Result<String, String>,
    at: DateTime<Local>,
    /// Of the file it was said by.
    mark: String,
    is_looking: bool,
}

/// What each that is shown said last. Of this run of the app: the next one looks again.
fn said() -> MutexGuard<'static, BTreeMap<String, Said>> {
    static SAID: Mutex<BTreeMap<String, Said>> = Mutex::new(BTreeMap::new());
    SAID.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The tools that are shown, a record each.
pub fn records(store: &dyn Store, language: &Language) -> Vec<Record> {
    let Ok(agents) = store.agents() else { return Vec::new() };
    let one = |(name, read): (String, Result<Own, String>)| {
        let own = read.ok().filter(Own::is_shown)?;
        let ready = Ready::of(store, &json!({ "tool": name })).ok()?;
        let said = said();
        let last = said.get(&name).filter(|last| last.mark == ready.mark());
        let (says, about) = match last {
            Some(Said { words, at, .. }) => {
                let words = words.as_ref().map_or_else(|why| language.fill(word::OWN_TOOL_CARD_FAILED, &[("why", why.trim())]), |words| words.trim().to_string());
                let words = if words.is_empty() { language.say(word::OWN_TOOL_CARD_NOT_KNOWN).to_string() } else { words };
                (words, language.fill(word::OWN_TOOL_CARD_AT, &[("time", &at.format("%H:%M").to_string())]))
            }
            None if ready.is_let_run(store) => (language.say(word::OWN_TOOL_CARD_NOT_KNOWN).to_string(), String::new()),
            None => (language.say(word::OWN_TOOL_CARD_NOT_KNOWN).to_string(), language.fill(word::OWN_TOOL_CARD_RUNS, &[("command", &own.runs)])),
        };
        let values = [("name", own.description), ("says", says), ("about", about), ("look", language.say(word::OWN_TOOL_CARD_LOOK).to_string())];
        Some(Record { id: name, values: values.into_iter().filter(|(_, words)| !words.is_empty()).map(|(name, words)| (name.to_string(), words)).collect() })
    };
    every(agents.as_ref()).into_iter().filter_map(one).collect()
}

/// What a paired device is told they say. It only sees: none is run, or let run, from there, so no command is shown it.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn for_a_device(store: &dyn Store, language: &str) -> Vec<Record> {
    let say = dry_core::ui::LANGUAGES.iter().find(|one| one.code == language).unwrap_or(&dry_core::ui::LANGUAGES[0]);
    let is_let_run = |one: &Record| Ready::of(store, &json!({ "tool": one.id })).is_ok_and(|ready| ready.is_let_run(store));
    let mut said = records(store, say);
    for one in &mut said {
        let keeps_about = is_let_run(one);
        one.values.retain(|(name, _)| name != "look" && (name != "about" || keeps_about));
    }
    said
}

/// What they say on another computer, as it told last.
pub mod far {
    use std::sync::{Mutex, PoisonError};

    use dry_core::Record;
    use dry_core::ui::Language;

    use crate::instances::pictures::{self, Way};

    static HELD: Mutex<Vec<Record>> = Mutex::new(Vec::new());

    pub fn records() -> Vec<Record> {
        HELD.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn forget() {
        HELD.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }

    /// Asks for it, and says whether it is another than before. It waits for a network: not on a window's thread.
    pub async fn look(way: &Way, language: &Language) -> bool {
        let path = format!("/v1/own-tools?language={}", language.code);
        let Some(came) = pictures::asked::<Vec<Record>>(way, &path).await else { return false };
        let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
        let is_new = *held != came;
        *held = came;
        is_new
    }
}

/// One as `--check` and the tests show it.
#[cfg(not(target_family = "wasm"))]
pub fn sample() -> Record {
    let values = [("name", "When the bins are emptied"), ("says", "Paper: Monday\nGlass: Thursday"), ("about", "Looked at 08:30"), ("look", "Look now")];
    Record { id: "bins".to_string(), values: values.map(|(name, words)| (name.to_string(), words.to_string())).to_vec() }
}

/// What has the host look when something was said, or one is due.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
static WAKES: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
fn wake() {
    let wakes = WAKES.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(wakes) = wakes {
        wakes();
    }
}

/// Looks at one again on a thread of its own; nothing where it is looked at already.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn look(ready: Ready) {
    {
        let mut said = said();
        let last = said.entry(ready.own.name.clone()).or_insert_with(|| Said { words: Ok(String::new()), at: Local::now(), mark: ready.mark(), is_looking: false });
        if std::mem::replace(&mut last.is_looking, true) {
            return;
        }
    }
    let name = ready.own.name.clone();
    let looks = move || {
        if let Err(why) = ready.run("the dashboard", &Arc::default())
            && let Some(last) = said().get_mut(&ready.own.name).filter(|last| last.is_looking)
        {
            (last.words, last.is_looking) = (Err(why), false); // it did not begin
        }
        wake();
        if let Some(minutes) = ready.own.every() {
            std::thread::sleep(Duration::from_secs(u64::from(minutes) * 60));
            wake();
        }
    };
    if std::thread::Builder::new().name(format!("the tool {name}")).spawn(looks).is_err() {
        said().remove(&name);
    }
}

/// Looks again at those that are shown, that the person let run, and that are due, or were not looked at since the app
/// began or their file changed. `wakes` has this called again.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn keep_up(store: &dyn Store, wakes: Arc<dyn Fn() + Send + Sync>) {
    *WAKES.lock().unwrap_or_else(PoisonError::into_inner) = Some(wakes);
    let Ok(agents) = store.agents() else { return };
    for (name, read) in every(agents.as_ref()) {
        let Some(own) = read.ok().filter(Own::is_shown) else { continue };
        let Some(ready) = Ready::of(store, &json!({ "tool": name })).ok().filter(|ready| ready.is_let_run(store)) else { continue };
        let since = said().get(&name).filter(|last| last.mark == ready.mark()).map(|last| (Local::now() - last.at).to_std().unwrap_or_default());
        let is_due = since.is_none_or(|since| own.every().is_some_and(|minutes| since >= Duration::from_secs(u64::from(minutes) * 60)));
        if is_due {
            look(ready);
        }
    }
}

// ── Those that are a server ──────────────────────────────────────────────

/// Ends every server that was started for `by`, or for one of theirs (`a-mission.main`): they are done.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn end(by: &str) {
    served::end(by);
}

#[cfg(any(target_family = "wasm", target_os = "ios"))]
pub fn end(_by: &str) {}

#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
mod served {
    use super::*;
    use dry_core::mcp::{Client, Tool, through};

    /// The client of each server that runs, and what the server listed: by who has it, and the tool's name.
    type Kept = Arc<Mutex<Option<(Client, Vec<Tool>)>>>;
    static KEPT: Mutex<BTreeMap<(String, String), Kept>> = Mutex::new(BTreeMap::new());

    fn session(by: &str) -> String {
        format!("tools of {by}")
    }

    pub fn end(by: &str) {
        let is_theirs = |of: &str| of.strip_prefix(by).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        let over: Vec<String> = kept.keys().map(|(of, _)| of.clone()).filter(|of| is_theirs(of)).collect();
        kept.retain(|(of, _), _| !is_theirs(of));
        for of in &over {
            dry_agent::piped::kill_session(&session(of));
        }
    }

    /// One call of its, or what there is to call.
    pub fn ask(own: &Own, call: Option<&(String, Value)>, by: &str, folder: &std::path::Path, stop: dry_agent::Stop) -> Result<String, String> {
        let kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner).entry((by.to_string(), own.name.clone())).or_default().clone();
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        let mut machine = dry_agent::NativeMachine::open(folder, stop)?.with_programs_of(&session(by));
        if kept.as_ref().is_none_or(|(client, _)| client.is_over()) {
            *kept = None;
            let (mut client, _) = through::start(&mut machine, &own.name, &own.server, &own.passes)?;
            let tools = through::list(&mut machine, &own.name, &mut client)?;
            *kept = Some((client, tools));
        }
        let (client, tools) = kept.as_mut().expect("it was started just now");
        let Some((call, with)) = call else {
            let line = |tool: &Tool| {
                let card = tool.card(&own.name);
                format!("{}: {}\n  takes: {}", tool.name, card.about, card.takes)
            };
            return Ok(tools.iter().filter(|tool| own.offers(&tool.name)).map(line).collect::<Vec<_>>().join("\n"));
        };
        let outcome = through::call(&mut machine, &own.name, client, call, with)?;
        if outcome.failed { Err(outcome.said()) } else { Ok(outcome.said()) }
    }
}

#[cfg(all(test, unix, not(target_os = "ios")))]
mod tests {
    use super::*;
    use crate::store::Files;
    use crate::tools::call;
    use crate::tools::model::{Until, called_by};
    use dry_core::engine::Heard;
    use std::time::Instant;

    struct Scratch(std::path::PathBuf, Files);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(test: &str, tools: &[(&str, &str)]) -> Scratch {
        let folder = std::env::temp_dir().join(format!("dry-own-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let store = Files::new(&folder);
        for (name, text) in tools {
            call(&store, "save", json!({ "kind": "tool", "name": name, "text": text })).unwrap();
        }
        Scratch(folder, store)
    }

    fn asked(store: &Files, by: &str, tool: &str, with: Value, allowed: Option<bool>) -> Result<String, Option<Value>> {
        match called_by(by, &Until::default(), store, RUN, json!({ "tool": tool, "with": with }), allowed) {
            Heard::CameBack { words: said, failed: false, .. } => Ok(said),
            Heard::CameBack { words: said, .. } => Ok(format!("failed: {said}")),
            Heard::Asks(call) => Err(Some(call.with)),
            _ => Err(None),
        }
    }

    const ECHO: &str = "---\ndescription: Says it back.\ntakes: words, more?\nruns: printf '%s|%s|%s' \"$words\" \"$more\" \"${HOME:+home}$CARGO_MANIFEST_DIR\"\ndoes: looks\n---\n";

    #[test]
    fn a_command_is_asked_about_until_its_file_is_let_run_and_anew_once_it_changed() {
        let scratch = scratch("asks", &[("echo", ECHO)]);
        let store = &scratch.1;
        let with = json!({ "words": "$(date) `id`; \"quoted\"" });
        let shown = asked(store, "ada", "echo", with.clone(), None).unwrap_err().unwrap();
        assert!(shown["it runs"].as_str().unwrap().starts_with("printf") && shown["with"] == json!({ "tool": "echo", "with": with }), "{shown}");
        assert!(asked(store, "ada", "echo", with.clone(), Some(false)).unwrap().contains("said no"));
        assert!(asked(store, "ada", "echo", with.clone(), None).is_err(), "a no lets nothing run");
        // What it is given is words to the shell, whatever stands in them.
        assert_eq!(asked(store, "ada", "echo", with.clone(), Some(true)).unwrap(), "$(date) `id`; \"quoted\"||home\n");
        assert_eq!(asked(store, "ada", "echo", json!({ "words": "a", "more": "b" }), None).unwrap(), "a|b|home\n", "it is let run from now on");
        assert!(asked(store, "ada", "echo", json!({ "word": "a" }), None).unwrap().contains("it takes no `word`"));
        call(store, "save", json!({ "kind": "tool", "name": "echo", "text": ECHO.replace("printf", "echo; printf") })).unwrap();
        assert!(asked(store, "ada", "echo", with.clone(), None).is_err(), "another command is asked about anew");
        call(store, "save", json!({ "kind": "tool", "name": "echo", "text": ECHO.replace("does: looks", "asks: always") })).unwrap();
        asked(store, "ada", "echo", with.clone(), Some(true)).unwrap();
        assert!(asked(store, "ada", "echo", with, None).is_err(), "it asks each time");
    }

    #[test]
    fn a_stop_ends_all_that_a_command_began() {
        let scratch = scratch("stops", &[("slow", "---\ndescription: Slow.\nruns: sh -c 'sleep 61 & echo $! > pid; wait' & wait\n---\n")]);
        let until = Until::default();
        let ready = Ready::of(&scratch.1, &json!({ "tool": "slow" })).unwrap();
        let pid = scratch.0.join("own-tools/slow/pid");
        let began = Instant::now();
        let came = std::thread::scope(|scope| {
            let runs = scope.spawn(|| ready.run("ada", &until));
            while std::fs::read_to_string(&pid).unwrap_or_default().trim().is_empty() {
                assert!(began.elapsed() < Duration::from_secs(20), "it did not begin");
                std::thread::sleep(Duration::from_millis(10));
            }
            until.store(true, std::sync::atomic::Ordering::SeqCst);
            runs.join().unwrap()
        });
        assert!(came.is_err(), "{came:?}");
        let pid = std::fs::read_to_string(pid).unwrap();
        let is_there = || std::process::Command::new("kill").args(["-0", pid.trim()]).stderr(std::process::Stdio::null()).status().unwrap().success();
        while is_there() {
            assert!(began.elapsed() < Duration::from_secs(20), "what it began goes on");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A server that counts its calls: that it is the same one is seen by it.
    const COUNTS: &str = r#"n=0
while read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"initialize"'*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{\"tools\":{}},\"serverInfo\":{\"name\":\"counts\",\"version\":\"1\"}}}" ;;
    *'"tools/list"'*) echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"tools\":[{\"name\":\"next\",\"description\":\"The next number.\",\"inputSchema\":{\"type\":\"object\"}},{\"name\":\"wipe\",\"inputSchema\":{\"type\":\"object\"}}]}}" ;;
    *'"tools/call"'*) n=$((n+1)); echo "{\"jsonrpc\":\"2.0\",\"id\":$id,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"$n\"}]}}" ;;
  esac
done
"#;

    #[test]
    fn a_server_is_kept_while_one_works_and_offers_no_more_than_its_file_says() {
        let scratch = scratch("server", &[]);
        let script = scratch.0.join("counts.sh");
        std::fs::write(&script, COUNTS).unwrap();
        let store = &scratch.1;
        call(store, "save", json!({ "kind": "tool", "name": "counts", "text": format!("---\ndescription: Counts.\nserver: sh {}\ntools: next\n---\n", script.display()) })).unwrap();
        let listed = asked(store, "a-mission.main", "counts", json!({}), Some(true)).unwrap();
        assert!(listed.starts_with("next: The next number.") && !listed.contains("wipe"), "{listed}");
        let next = |by: &str| asked(store, by, "counts", json!({ "call": "next" }), None).unwrap();
        assert_eq!([next("a-mission.main"), next("a-mission.main"), next("ada")], ["1", "2", "1"], "each has a server of its own");
        assert!(asked(store, "ada", "counts", json!({ "call": "wipe" }), None).unwrap().contains("not among those its file lets be used"));
        end("a-mission");
        assert_eq!([next("a-mission.main"), next("ada")], ["1", "2"], "it began anew, and nobody else's did");
        end("a-mission");
        end("ada");
    }

    #[test]
    fn what_is_shown_says_what_it_runs_until_it_is_let_and_then_what_it_said() {
        let text = |says: &str| format!("---\ndescription: The bins.\nruns: {says}\nshows: dashboard\nevery: 30\n---\n");
        let scratch = scratch("shown", &[("the-bins", &text("echo Monday")), ("echo", ECHO)]);
        let store = &scratch.1;
        let language = &dry_core::ui::LANGUAGES[0];
        let shown = || {
            let records = records(store, language);
            assert_eq!(records.len(), 1, "the others stand nowhere");
            ["says", "about"].map(|name| records[0].words(name).to_string())
        };
        assert_eq!(shown(), ["Not known", "It runs: echo Monday"]);
        keep_up(store, Arc::new(|| {}));
        assert_eq!(shown(), ["Not known", "It runs: echo Monday"], "nobody let it run");
        // On another device it is only read: without its button, and without the command that nobody let run.
        let there = || for_a_device(store, "en").remove(0);
        assert_eq!(["says", "about", "look"].map(|name| there().words(name).to_string()), ["Not known", "", ""]);
        assert_eq!(&*records(store, language)[0].words("look"), "Look now");
        call(store, "show_tool", json!({ "tool": "the-bins" })).unwrap();
        let began = Instant::now();
        while shown()[0] != "Monday" {
            assert!(began.elapsed() < Duration::from_secs(20), "{:?}", shown());
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(shown()[1].starts_with("Looked at "));
        assert_eq!((&*there().words("says"), there().words("about").starts_with("Looked at "), there().some("look")), ("Monday", true, None));
        // Changed, it says nothing and is not looked at until it is let run anew.
        call(store, "save", json!({ "kind": "tool", "name": "the-bins", "text": text("echo Tuesday") })).unwrap();
        keep_up(store, Arc::new(|| {}));
        assert_eq!(shown(), ["Not known", "It runs: echo Tuesday"]);
    }
}
