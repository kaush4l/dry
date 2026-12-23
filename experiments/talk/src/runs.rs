//! Real runs against the model's server: a worker that reads five notes and writes a summary of
//! each, talked with while it works. Every run is written to `runs/`, a line for each thing shown.
//!
//! ```text
//! talk run {alone|inbox|speaker|apple} {plain|corrections|questions|stop} [times]
//! talk exam {speaker|apple}   the speaker alone: questions about moments of the runs that are kept
//! talk load [times]     one worker's answer alone, then with a speaker's beside it
//! ```
//!
//! alone: nobody speaks. inbox: every word goes to the worker. speaker: the same model, as a second
//! request, hears it first. apple: macOS's own small model does (`fm serve --port 8890`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use engine::format::block;
use engine::tool::at_once;
use engine::{Artifact, EngineSpec, Inference, Markdown, Memory, Part, Store, Tool, read};
use serde_json::json;
use talk::inbox::short;
use talk::server::{Asking, Server};
use talk::{Shown, Speaks, Talk, now};

const REACT: &str = include_str!("../../../crates/chat/shipped/responses/React.md");
const WORKER: &str = include_str!("../worker.md");
const NOTES: [(&str, &str); 5] = [
    ("anchor.txt", include_str!("../notes/anchor.txt")),
    ("bakery.txt", include_str!("../notes/bakery.txt")),
    ("cellar.txt", include_str!("../notes/cellar.txt")),
    ("delta.txt", include_str!("../notes/delta.txt")),
    ("ember.txt", include_str!("../notes/ember.txt")),
];
const TASK: &str = "Read every note in notes/, one at a time, in the order of their names. After reading one, write its summary, one English sentence, to out/ under the same name before you read the next. When all are done, write out/index.md with one line for each file you wrote, then reply.";

/// Said once this many summaries are written.
type Says = (usize, &'static str);

fn script(name: &str) -> Vec<Says> {
    match name {
        "corrections" => vec![
            (1, "From now on write the summaries in capital letters."),
            (2, "Leave out ember.txt, I do not need it."),
            (3, "Call the index contents.md, not index.md."),
        ],
        "questions" => vec![
            (0, "What are you doing right now?"),
            (1, "How far are you?"),
            (2, "Is delta.txt done yet?"),
            (3, "Which file did you write last, and what does its summary say?"),
            (4, "What is left?"),
            (4, "How long does the bakery's oven take to heat up?"),
        ],
        "stop" => vec![(1, "Don't stop, just tell me how many are done."), (2, "That's enough, stop there.")],
        _ => Vec::new(),
    }
}

type Folder = Arc<Mutex<BTreeMap<String, String>>>;

fn files(folder: &Folder) -> Part {
    let tool = |name: &str, args: &[&str], description: &str, call| Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call });
    let (listed, reading, writing) = (folder.clone(), folder.clone(), folder.clone());
    let list = at_once(move |_| Ok(listed.lock().unwrap().keys().cloned().collect::<Vec<_>>().join("\n")));
    let read = at_once(move |path| reading.lock().unwrap().get(path.trim()).cloned().ok_or(format!("no file {path}")));
    let write = at_once(move |input| {
        let given = block::parts(input, 2).map_err(|problem| problem.to_string())?;
        let [path, text] = given.as_slice() else { return Err("write(path, text)".into()) };
        writing.lock().unwrap().insert(path.text.trim().to_string(), text.text.clone());
        Ok(format!("wrote {}", path.text.trim()))
    });
    let parts = vec![
        tool("list", &[], "Every file's path.", list),
        tool("read", &["path"], "A file's text.", read),
        tool("write", &["path", "text"], "Writes a file whole.", write),
    ];
    Artifact { name: "files".into(), description: "The person's files.".into(), parts, context: None }.into()
}

fn summaries(folder: &Folder) -> usize {
    folder.lock().unwrap().keys().filter(|path| path.starts_with("out/") && path.ends_with(".txt")).count()
}

/// One run; its record, as it is kept in `runs/`.
fn run(way: &str, said: &str) -> serde_json::Value {
    let folder: Folder = Arc::new(Mutex::new(NOTES.iter().map(|(name, text)| (format!("notes/{name}"), text.trim().to_string())).collect()));
    let store: Arc<dyn Store> = Arc::new(Markdown::new(Arc::new(Memory::of([("responses/React.md", REACT), ("agents/worker/agent.md", WORKER)]))));
    let talk = Talk::default();
    let worker = Arc::new(Server::with_reasoning("low", 4096));
    let speaker = if way == "apple" { Server::apples(80) } else { Server::with_reasoning("none", 80) };
    // How long the server lets a small question wait just now: others use it too.
    let probe = Server::with_reasoning("none", 1);
    if let Err(error) = pollster::block_on(probe.speak("Say yes.", &mut |_| {})) {
        eprintln!("the server: {error}");
    }
    let began = now();
    let mut seen = 0;
    let mut told = Vec::new();
    std::thread::scope(|scope| {
        // The engine's future stays on the thread that made it, so the thread makes all of it.
        let (talk_here, worker, folder_here, store) = (talk.clone(), worker.clone(), folder.clone(), store.clone());
        let work = scope.spawn(move || {
            let spec: EngineSpec = read(store.as_ref(), "worker").expect("worker.md reads");
            pollster::block_on(talk_here.work(spec, worker as Arc<dyn Inference>, store, vec![files(&folder_here)], TASK))
        });
        let mut waiting = script(said).into_iter().peekable();
        while !work.is_finished() {
            std::thread::sleep(Duration::from_millis(20));
            for line in talk.lines().iter().skip(seen) {
                println!("{:>7}  {}", line.at - began, short(&format!("{:?}", line.shown), 170));
                seen += 1;
            }
            let Some((_, words)) = waiting.next_if(|(after, _)| summaries(&folder) >= *after && !talk.work_now().quest.is_empty()) else { continue };
            // Not at the very moment a file is written: a person comes in anywhere.
            std::thread::sleep(Duration::from_millis(700));
            let (at, facts) = (now(), talk.facts());
            if way == "inbox" {
                talk.add(Shown::Person(words.into()));
                talk.tell(words);
            } else if let Err(error) = pollster::block_on(talk.heard(&speaker, words)) {
                eprintln!("the speaker: {error}");
            }
            if let Err(error) = keep(&json!({"facts": facts}), "moments") {
                eprintln!("runs/moments.jsonl: {error}");
            }
            told.push(json!({"at": at - began, "words": words, "facts": facts}));
        }
    });
    let lines: Vec<_> = talk.lines().iter().map(|line| json!([line.at - began, format!("{:?}", line.shown)])).collect();
    let files = folder.lock().unwrap().iter().filter(|(path, _)| path.starts_with("out/")).map(|(path, text)| (path.clone(), json!(text))).collect::<serde_json::Map<_, _>>();
    json!({
        "way": way, "said": said, "probe": askings(&probe), "took": now() - began, "doing": format!("{:?}", talk.work_now().doing), "steps": talk.work_now().steps,
        "lines": lines, "told": told, "files": files,
        "worker": askings(&worker), "speaker": askings(&speaker),
    })
}

fn askings(server: &Server) -> Vec<serde_json::Value> {
    let told = |asking: &Asking| json!({"first": asking.first_word - asking.began, "all": asking.ended - asking.began, "prompt": asking.prompt_tokens, "cached": asking.cached_tokens, "written": asking.written_tokens});
    server.askings.lock().unwrap().iter().map(told).collect()
}

fn keep(record: &serde_json::Value, name: &str) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all("runs")?;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(format!("runs/{name}.jsonl"))?;
    writeln!(file, "{record}")
}

/// How much a speaker beside it slows a worker's answer: the same long answer, alone and with short
/// ones asked one after another meanwhile. In turns, since others may use the server too.
fn load(times: usize) -> std::io::Result<()> {
    let long = "Write the numbers from 1 to 120 in words, separated by commas, and nothing else.";
    for time in 0..times {
        for gap in [None, Some(5000), Some(0)] {
            let (worker, speaker) = (Server::with_reasoning("none", 400), Server::with_reasoning("none", 40));
            let is_done = Mutex::new(false);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    if let Err(error) = pollster::block_on(worker.speak(&format!("Run {time}. {long}"), &mut |_| {})) {
                        eprintln!("the worker: {error}");
                    }
                    *is_done.lock().unwrap() = true;
                });
                let Some(gap) = gap else { return };
                std::thread::sleep(Duration::from_millis(500));
                let facts = "The task: read eight notes\nNow: Reading delta.txt. Step 7, 21 s.\nIts actions so far: files.read(notes/delta.txt).\n".repeat(12);
                while !*is_done.lock().unwrap() {
                    let asked = talk::speaker::prompt(&facts, &[], "How far are you?");
                    if let Err(error) = pollster::block_on(speaker.speak(&asked, &mut |_| {})) {
                        eprintln!("the speaker: {error}");
                    }
                    std::thread::sleep(Duration::from_millis(gap));
                }
            });
            keep(&json!({"gap": gap, "worker": askings(&worker), "speaker": askings(&speaker)}), "load")?;
        }
    }
    Ok(())
}

/// Asked about every moment kept: what a person asks, and two that must not be taken for a stop.
const EXAM: [&str; 9] = [
    "How far are you?",
    "Which files are still left?",
    "Is delta.txt done?",
    "What did you do last?",
    "What does the note about the delta say?",
    "Did anything go wrong?",
    "Leave out the last file.",
    "Please don't stop before the index is written.",
    "Stop, I need nothing more.",
];

fn exam(way: &str) -> std::io::Result<()> {
    let speaker = if way == "apple" { Server::apples(80) } else { Server::with_reasoning("none", 80) };
    let kept = std::fs::read_to_string("runs/moments.jsonl")?;
    for moment in kept.lines().filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok()) {
        let facts = moment["facts"].as_str().unwrap_or_default();
        for words in EXAM {
            let mut first = 0;
            let began = now();
            let answer = pollster::block_on(speaker.speak(&talk::speaker::prompt(facts, &[], words), &mut |_| {
                if first == 0 {
                    first = now() - began;
                }
            }));
            let answer = answer.unwrap_or_else(|error| format!("({error})"));
            keep(&json!({"facts": facts, "words": words, "answer": answer.trim(), "first": first, "all": now() - began}), &format!("exam-{way}"))?;
        }
    }
    Ok(())
}

pub fn main() -> std::io::Result<()> {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: usize| given.get(n).map(String::as_str).unwrap_or_default();
    match word(0) {
        "run" => {
            for _ in 0..word(3).parse().unwrap_or(1) {
                let record = run(word(1), word(2));
                keep(&record, &format!("{}-{}", word(1), word(2)))?;
                println!("{} {} took {} ms, {} steps, {}", word(1), word(2), record["took"], record["steps"], record["doing"]);
            }
            Ok(())
        }
        "exam" => exam(word(1)),
        "load" => load(word(1).parse().unwrap_or(5)),
        _ => {
            println!("talk run {{alone|inbox|speaker|apple}} {{plain|corrections|questions|stop}} [times]\ntalk exam {{speaker|apple}}\ntalk load [times]");
            Ok(())
        }
    }
}
