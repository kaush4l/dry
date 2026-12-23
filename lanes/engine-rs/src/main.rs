//! The engine, as a plain script.
//!
//! An engine is one chat: a template and its history. Nothing lives in memory that is not
//! also in a file, so the script can stop at any moment and go on from the files.
//!
//! Where an engine's elements are kept:
//!   its template (system instructions)   engines/{name}.md, or the table `engines` in SQLite
//!   its history (every message)          history/{name}.md, added to as each message comes
//!
//! The unit of work is one step: read the template and the history, make the engine, ask the
//! model once, add its answer to the history, and let the engine go. A short question is one
//! step. A long task is many steps, one after another, until the answer says it is done. What
//! the person types is added to the history at once, also in the middle of a task: the next
//! step reads it, so the person can steer.
//!
//!   cargo run -- chat                         instructions from engines/chat.md
//!   cargo run -- counter                      a long task to steer while it runs
//!   cargo run -- chat --db engines.db         instructions from SQLite

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

/// Steps one task may take before it stops and waits for the person.
const MOST_STEPS: usize = 30;

// ---------------------------------------------------------------------------------------------------------
// The template, and the readers that get its elements.
// ---------------------------------------------------------------------------------------------------------

/// The elements a prompt is put together from. Where they were read from does not matter here.
#[derive(Debug)]
struct PromptTemplate {
    name: String,
    description: String,
    instructions: String,
}

/// Reads an engine's template by its name. One implementation per place it can be kept.
trait PromptReader: Send {
    fn read(&self, name: &str) -> Result<PromptTemplate, String>;
}

/// Reads `{folder}/{name}.md`, an engine file: the words above the first `## ` are the
/// description, everything under `## instructions` is the instructions.
struct MarkdownReader {
    folder: PathBuf,
}

impl PromptReader for MarkdownReader {
    fn read(&self, name: &str) -> Result<PromptTemplate, String> {
        let path = self.folder.join(format!("{name}.md"));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let description = text.split("\n## ").next().unwrap_or("").trim().to_string();
        let instructions = text
            .split_once("## instructions")
            .map(|(_, under)| under.trim().to_string())
            .ok_or(format!("{}: there is no `## instructions`", path.display()))?;
        Ok(PromptTemplate { name: name.to_string(), description, instructions })
    }
}

/// Reads the row `name` of the table `engines(name, description, instructions)`.
struct SqliteReader {
    file: PathBuf,
}

impl PromptReader for SqliteReader {
    fn read(&self, name: &str) -> Result<PromptTemplate, String> {
        let db = rusqlite::Connection::open(&self.file).map_err(|e| format!("{}: {e}", self.file.display()))?;
        db.query_row("SELECT description, instructions FROM engines WHERE name = ?1", [name], |row| {
            Ok(PromptTemplate { name: name.to_string(), description: row.get(0)?, instructions: row.get(1)? })
        })
        .map_err(|e| format!("{}: engine {name:?}: {e}", self.file.display()))
    }
}

// ---------------------------------------------------------------------------------------------------------
// The response: the contract of what an answer must be.
// ---------------------------------------------------------------------------------------------------------

/// The fields an answer must have, each with what it is for. Its instructions go last in the prompt,
/// and the model's answer is parsed back into its fields.
struct Response {
    fields: Vec<(&'static str, &'static str)>,
}

/// One answer, parsed back: each field of the contract and its value, in the contract's order.
#[derive(Debug)]
struct Answer {
    values: Vec<(String, String)>,
}

impl Answer {
    fn get(&self, field: &str) -> &str {
        self.values.iter().find(|(name, _)| name == field).map(|(_, value)| value.as_str()).unwrap_or("")
    }

    /// Whether the task goes on: only when the answer says `"done": "no"`.
    fn goes_on(&self) -> bool {
        self.get("done") == "no"
    }
}

impl Response {
    fn new(fields: Vec<(&'static str, &'static str)>) -> Response {
        Response { fields }
    }

    /// The contract every engine answers with, for now.
    fn standard() -> Response {
        Response::new(vec![
            ("thinking", "one short sentence on what you do in this answer"),
            ("say", "what the person sees: your answer, or how the task is going"),
            ("done", "\"yes\" when the task is finished and you wait for the person; \"no\" to take another step"),
        ])
    }

    /// The instructions put at the end of the prompt.
    fn instructions(&self) -> String {
        let fields: Vec<String> = self.fields.iter().map(|(name, says)| format!("- \"{name}\": {says}")).collect();
        format!(
            "## Response format\nAnswer with one JSON object and nothing else, with these fields:\n{}",
            fields.join("\n")
        )
    }

    /// The first JSON object in the model's words. A model sometimes writes several answers at
    /// once; only the first is this step's.
    fn first_object(words: &str) -> Result<&str, String> {
        let start = words.find('{').ok_or(format!("no JSON object in: {words}"))?;
        let mut objects = serde_json::Deserializer::from_str(&words[start..]).into_iter::<serde_json::Value>();
        match objects.next() {
            Some(Ok(_)) => Ok(&words[start..start + objects.byte_offset()]),
            Some(Err(e)) => Err(format!("{e} in: {words}")),
            None => Err(format!("no JSON object in: {words}")),
        }
    }

    /// The model's words, parsed back into the contract's fields.
    fn parse(&self, words: &str) -> Result<Answer, String> {
        let object: serde_json::Value = serde_json::from_str(Response::first_object(words)?).map_err(|e| format!("{e} in: {words}"))?;
        let mut values = Vec::new();
        for (name, _) in &self.fields {
            let value = match &object[*name] {
                serde_json::Value::String(text) => text.clone(),
                serde_json::Value::Null => return Err(format!("the answer has no \"{name}\": {words}")),
                other => other.to_string(),
            };
            values.push((name.to_string(), value));
        }
        Ok(Answer { values })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The history: every message, kept as text a person can read and change.
// ---------------------------------------------------------------------------------------------------------

/// One message: who said it (`user` or `assistant`) and what was said.
#[derive(Clone, Debug, PartialEq)]
struct Message {
    role: String,
    content: String,
}

/// A message as text: a `## role` line, then what was said, then a blank line.
impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        writeln!(f, "## {}\n{}\n", self.role, self.content)
    }
}

/// The messages so far, oldest first.
#[derive(Debug, Default, PartialEq)]
struct History {
    messages: Vec<Message>,
}

/// History as text: its messages, one after another.
///
///   ## user
///   What is 17 times 3?
///
///   ## assistant
///   {"thinking": "...", "say": "51", "done": "yes"}
impl std::fmt::Display for History {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        self.messages.iter().try_for_each(|m| write!(f, "{m}"))
    }
}

impl History {
    /// The text `to_string` gives, read back into a History.
    fn parse(text: &str) -> Result<History, String> {
        let mut messages: Vec<Message> = Vec::new();
        for line in text.lines() {
            if let Some(role) = line.strip_prefix("## ") {
                if role != "user" && role != "assistant" {
                    return Err(format!("`## {role}`: a message is `## user` or `## assistant`"));
                }
                messages.push(Message { role: role.to_string(), content: String::new() });
            } else if let Some(last) = messages.last_mut() {
                last.content.push_str(line);
                last.content.push('\n');
            } else if !line.trim().is_empty() {
                return Err(format!("text before the first `## user`: {line}"));
            }
        }
        for m in &mut messages {
            m.content = m.content.trim().to_string();
        }
        Ok(History { messages })
    }

    /// Whether there is work: the person said something not answered yet, or the last
    /// answer said the task goes on.
    fn has_work(&self, response: &Response) -> bool {
        match self.messages.last() {
            None => false,
            Some(m) if m.role == "user" => true,
            Some(m) => response.parse(&m.content).is_ok_and(|a| a.goes_on()),
        }
    }
}

/// Where an engine's history is kept. Read whole at the start of a step; each new message
/// is added at its end the moment it comes, by whoever has it.
trait HistoryStore: Send + Sync {
    fn read(&self, name: &str) -> Result<History, String>;
    fn add(&self, name: &str, message: &Message) -> Result<(), String>;
}

/// Keeps `{folder}/{name}.md`. No file yet: an empty history.
struct MarkdownHistory {
    folder: PathBuf,
}

impl HistoryStore for MarkdownHistory {
    fn read(&self, name: &str) -> Result<History, String> {
        let path = self.folder.join(format!("{name}.md"));
        match std::fs::read_to_string(&path) {
            Ok(text) => History::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(History::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Adds one message at the end of the file, in one write, so a message the person adds
    /// while a step runs is never lost.
    fn add(&self, name: &str, message: &Message) -> Result<(), String> {
        let path = self.folder.join(format!("{name}.md"));
        std::fs::create_dir_all(&self.folder).map_err(|e| format!("{}: {e}", self.folder.display()))?;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        file.write_all(message.to_string().as_bytes()).map_err(|e| format!("{}: {e}", path.display()))
    }
}

// ---------------------------------------------------------------------------------------------------------
// Inference: asking the model.
// ---------------------------------------------------------------------------------------------------------

/// Asks a model, and gives back its words.
trait Inference {
    fn ask(&self, messages: &[Message]) -> Result<String, String>;
}

/// An OpenAI-style chat completions endpoint.
struct ChatInference {
    address: String,
    model: String,
    max_tokens: u32,
}

impl Inference for ChatInference {
    fn ask(&self, messages: &[Message]) -> Result<String, String> {
        let messages: Vec<serde_json::Value> =
            messages.iter().map(|m| serde_json::json!({ "role": m.role, "content": m.content })).collect();
        let body = serde_json::json!({ "model": self.model, "max_tokens": self.max_tokens, "messages": messages });
        let reply = ureq::post(format!("{}/chat/completions", self.address))
            .header("content-type", "application/json")
            .send(body.to_string())
            .map_err(|e| format!("asking {}: {e}", self.address))?
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("reading the answer: {e}"))?;
        let reply: serde_json::Value = serde_json::from_str(&reply).map_err(|e| format!("{e}: {reply}"))?;
        reply["choices"][0]["message"]["content"].as_str().map(str::to_string).ok_or(format!("no words in: {reply}"))
    }
}

/// The application's own inference: what an engine uses when it is given none.
/// The model on this machine, unless DRY_MODEL_ADDRESS and DRY_MODEL say another.
fn app_inference() -> Box<dyn Inference> {
    Box::new(ChatInference {
        address: std::env::var("DRY_MODEL_ADDRESS").unwrap_or("http://127.0.0.1:8873/v1".into()),
        model: std::env::var("DRY_MODEL").unwrap_or("Qwen4-35B-A3B-Deckard-CP2-q4q8-mtp".into()),
        max_tokens: 4096,
    })
}

// ---------------------------------------------------------------------------------------------------------
// Tools: none yet. Here so the engine has its place for them.
// ---------------------------------------------------------------------------------------------------------

trait Tool {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
}

// ---------------------------------------------------------------------------------------------------------
// The engine: one chat, made new for each step from what is kept.
// ---------------------------------------------------------------------------------------------------------

struct Engine {
    template: PromptTemplate,
    history: History,
    tools: Vec<Box<dyn Tool>>,
    response: Response,
    inference: Box<dyn Inference>,
}

impl Engine {
    /// The initialize. No inference given: the application's own.
    fn new(
        template: PromptTemplate,
        history: History,
        tools: Vec<Box<dyn Tool>>,
        response: Response,
        inference: Option<Box<dyn Inference>>,
    ) -> Engine {
        Engine { template, history, tools, response, inference: inference.unwrap_or_else(app_inference) }
    }

    /// The system prompt, put together from the template's elements, the tools and, last, the response format.
    fn system_prompt(&self) -> String {
        let mut parts = vec![self.template.instructions.clone()];
        if !self.tools.is_empty() {
            let tools: Vec<String> = self.tools.iter().map(|t| format!("- {}: {}", t.name(), t.description())).collect();
            parts.push(format!("## Tools\n{}", tools.join("\n")));
        }
        parts.push(self.response.instructions());
        parts.join("\n\n")
    }

    /// One step (`loop` is a word Rust keeps for itself): ask the model once, from the history as
    /// it is now. Gives back the answer and the message to add; the engine is used up.
    fn step(self) -> Result<(Answer, Message), String> {
        let mut messages = vec![Message { role: "system".into(), content: self.system_prompt() }];
        messages.extend(self.history.messages.iter().cloned());
        // The model answers a person: after its own last answer, it is told to go on.
        if messages.last().is_some_and(|m| m.role == "assistant") {
            messages.push(Message { role: "user".into(), content: "Go on.".into() });
        }
        let words = self.inference.ask(&messages)?;
        let answer = self.response.parse(&words)?;
        // Kept: this step's answer alone, not whatever the model wrote after it.
        let kept = Response::first_object(&words)?.to_string();
        Ok((answer, Message { role: "assistant".into(), content: kept }))
    }
}

/// One step, start to end: read what is kept, make the engine, ask once, add the answer, let it go.
fn step(name: &str, engines: &dyn PromptReader, histories: &dyn HistoryStore) -> Result<Answer, String> {
    let engine = Engine::new(engines.read(name)?, histories.read(name)?, Vec::new(), Response::standard(), None);
    let (answer, message) = engine.step()?;
    histories.add(name, &message)?;
    Ok(answer)
}

// ---------------------------------------------------------------------------------------------------------
// The worker: takes steps while there is work, and waits when there is none.
// ---------------------------------------------------------------------------------------------------------

/// What the terminal tells the worker.
enum Wake {
    /// Something was added to the history: look again.
    Look,
    /// The person is gone: finish the task at hand, then end.
    End,
}

fn worker(name: String, engines: Box<dyn PromptReader>, histories: &dyn HistoryStore, wake: mpsc::Receiver<Wake>) {
    let mut ending = false;
    loop {
        // Work while the history says there is work.
        for _ in 0..MOST_STEPS {
            match histories.read(&name) {
                Ok(history) if history.has_work(&Response::standard()) => {}
                Ok(_) => break,
                Err(why) => {
                    eprintln!("! {why}");
                    break;
                }
            }
            match step(&name, engines.as_ref(), histories) {
                Ok(answer) => println!("  {}{}", answer.get("say"), if answer.goes_on() { "  …" } else { "" }),
                Err(why) => {
                    eprintln!("! {why}");
                    break;
                }
            }
        }
        if ending {
            return;
        }
        // No work: wait until the terminal says something.
        match wake.recv() {
            Ok(Wake::Look) => {}
            Ok(Wake::End) | Err(_) => ending = true,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The script: the terminal is the UI.
// ---------------------------------------------------------------------------------------------------------

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name = args.get(1).filter(|a| !a.starts_with("--")).cloned().unwrap_or("chat".into());
    let engines: Box<dyn PromptReader> = match args.iter().position(|a| a == "--db") {
        Some(i) => Box::new(SqliteReader { file: PathBuf::from(args.get(i + 1).expect("--db needs a file")) }),
        None => Box::new(MarkdownReader { folder: PathBuf::from("engines") }),
    };
    let histories: &'static dyn HistoryStore = Box::leak(Box::new(MarkdownHistory { folder: PathBuf::from("history") }));

    // Start: the UI from what was kept, or blank.
    let template = engines.read(&name).unwrap_or_else(|e| panic!("{e}"));
    let history = histories.read(&name).unwrap_or_else(|e| panic!("{e}"));
    println!("{}: {}", template.name, template.description);
    if history.messages.is_empty() {
        println!("(a new chat)");
    }
    for m in &history.messages {
        match m.role.as_str() {
            "user" => println!("> {}", m.content),
            _ => println!("  {}", Response::standard().parse(&m.content).map(|a| a.get("say").to_string()).unwrap_or(m.content.clone())),
        }
    }
    println!("Type at any time, also while it works. Empty line or ctrl-D ends.");

    // The worker takes the steps; it starts by finishing any task that was going on.
    let (tell, wake) = mpsc::channel();
    let for_worker = name.clone();
    let worker = thread::spawn(move || worker(for_worker, engines, histories, wake));

    // The terminal: whatever the person types goes into the history at once.
    for line in io::stdin().lock().lines() {
        let line = line.unwrap_or_default();
        if line.trim().is_empty() {
            break;
        }
        match histories.add(&name, &Message { role: "user".into(), content: line.trim().to_string() }) {
            Ok(()) => tell.send(Wake::Look).ok(),
            Err(why) => Some(eprintln!("! {why}")),
        };
    }
    tell.send(Wake::End).ok();
    worker.join().ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_history_reads_back_what_it_wrote() {
        let history = History {
            messages: vec![
                Message { role: "user".into(), content: "What is 17 times 3?\nAnd plus one?".into() },
                Message { role: "assistant".into(), content: r#"{"thinking": "multiply", "say": "51", "done": "yes"}"#.into() },
            ],
        };
        assert_eq!(History::parse(&history.to_string()), Ok(history));
    }

    #[test]
    fn only_the_first_of_several_answers_counts() {
        let words = "{\"thinking\": \"a\", \"say\": \"17\", \"done\": \"no\"}\n\n{\"thinking\": \"b\", \"say\": \"16\", \"done\": \"no\"}";
        assert_eq!(Response::standard().parse(words).unwrap().get("say"), "17");
        assert_eq!(Response::first_object(words).unwrap(), "{\"thinking\": \"a\", \"say\": \"17\", \"done\": \"no\"}");
    }

    #[test]
    fn a_history_refuses_an_unknown_role() {
        assert!(History::parse("## system\nhello\n").is_err());
    }

    #[test]
    fn there_is_work_after_the_person_speaks_and_while_a_task_goes_on() {
        let said = |role: &str, content: &str| Message { role: role.into(), content: content.into() };
        let r = Response::standard();
        let going = r#"{"thinking": "", "say": "3", "done": "no"}"#;
        let finished = r#"{"thinking": "", "say": "8", "done": "yes"}"#;
        assert!(!History::default().has_work(&r));
        assert!(History { messages: vec![said("user", "count")] }.has_work(&r));
        assert!(History { messages: vec![said("user", "count"), said("assistant", going)] }.has_work(&r));
        assert!(!History { messages: vec![said("user", "count"), said("assistant", finished)] }.has_work(&r));
        // The person steers in the middle: their message is the last, so there is work.
        assert!(History { messages: vec![said("assistant", going), said("user", "backwards")] }.has_work(&r));
    }
}
