//! trial.rs: gives an agent real requests with the model on this machine, and keeps what came of
//! them for a person to read. It takes many minutes, so it runs only when asked for:
//!
//! ```text
//! TRIAL=maintain TRIAL_OUT=/tmp/maintain cargo test -p chat -- --ignored --nocapture trial
//!
//! trials/{TRIAL}.md   agent: builder          who is asked
//!                     window: 16384           a model that reads no more than this, when said
//!                     long: mend              what is in the folder before it, and whether it is right
//!                                             after it: a task of trials/long.py
//!                     ---                     then the requests, one after the other; one that
//!                     {a request}             begins with `(new chat)` has the chat cleared first
//! TRIAL_OUT/kept/         agents, chats and settings, as the app keeps them; what is there before
//!                         the trial is used, so an agent of one's own can be tried
//! TRIAL_OUT/0/            the agent's folder before it, when the trial goes on from a finished build
//! TRIAL_OUT/answers.txt   each answer to the letter, as soon as it comes
//! TRIAL_OUT/{n}.md        the steps of request n: every prompt, answer and call
//! TRIAL_OUT/{n}/          the agent's folder after it
//!
//! TRIAL_WINDOW=8192                       in place of the file's own
//! TRIAL_BASE=http://… TRIAL_MODEL=system  another server, asked with nothing set of a model's own
//! TRIAL_MOST=60                           it ends after so many answers: a model may go round for ever
//! TRIAL_COUNT=fm                          tokens as `fm count-tokens` counts them
//! TRIAL_CALLS=words                       how the model calls a tool: tools or words, words left out
//! TRIAL_PROGRAM='claude -p --model …'     a program as the model: the prompt on its input, its answer what
//!                                         it writes, started as the app starts one
//! ```

mod first;
mod small;

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use engine::files::Disk;
use engine::inference::session::News;
use engine::inference::tools::Calls;
use engine::inference::{Asked, Gave, Offered, Picture};
use engine::{Answered, Called, Error, Inference, Markdown, Role, Store};

use crate::building::tools;
use crate::stand_in::StandIn;
use crate::theme::Themes;
use crate::{self as chat, Program, RequestState, Settings};

const CLEARED: &str = "(new chat)";
const BASE: &str = "http://127.0.0.1:8873/v1";
const MODEL: &str = "Muse-Glimmer-1.5-30B-oQ4e-q4q8";

/// The model asked, perhaps as one that reads less, with each of its answers written down.
struct Watched {
    model: Arc<dyn Inference>,
    window: Option<usize>,
    answers: PathBuf,
    /// The tokens of each prompt that was sent, and the seconds its answer took.
    sent: Arc<Mutex<Vec<(usize, f32)>>>,
}

/// What a command writes when it is given `words` on its input.
fn given_to(command: &mut Command, words: &str) -> Result<String, Error> {
    let failed = |problem: std::io::Error| Error::Model(problem.to_string());
    let mut asked = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(failed)?;
    asked.stdin.take().unwrap().write_all(words.as_bytes()).map_err(failed)?;
    let came = asked.wait_with_output().map_err(failed)?;
    let (said, problem) = (String::from_utf8_lossy(&came.stdout).trim().to_string(), String::from_utf8_lossy(&came.stderr).trim().to_string());
    if came.status.success() { Ok(said) } else { Err(Error::Model(format!("{}: {said} {problem}", came.status))) }
}

/// By the tokenizer of the model on the device, which no server of its own counts with.
fn counted_by_fm(text: &str) -> Option<usize> {
    given_to(Command::new("fm").args(["count-tokens", "--quiet"]), text).ok()?.parse().ok()
}

impl Inference for Watched {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move { Ok(self.ask_within(prompt, picture, None).await?.words) })
    }

    fn ask_within<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>) -> Asked<'a, Result<Answered, Error>> {
        Box::pin(async move { Ok(self.ask_with(prompt, picture, most, &[]).await?.answered) })
    }

    fn ask_with<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>, tools: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move {
            let answers: Option<usize> = std::env::var("TRIAL_MOST").ok().and_then(|answers| answers.parse().ok());
            if answers.is_some_and(|answers| self.sent.lock().unwrap().len() >= answers) {
                return Err(Error::Stopped("the trial ends here: it went on for as many answers as it may".into()));
            }
            let beside: String = tools.iter().map(|tool| format!("{} {} {}\n", tool.name, tool.description, tool.takes)).collect();
            let sent = format!("{prompt}{beside}");
            let tokens = self.count(&sent).await.unwrap_or(sent.chars().count() / 4);
            let began = Instant::now();
            let gave = match tools {
                [] => self.model.ask_within(prompt, picture, most).await.map(|answered| Gave { answered, ..Gave::default() }),
                tools => self.model.ask_with(prompt, picture, most, tools).await,
            };
            self.sent.lock().unwrap().push((tokens, began.elapsed().as_secs_f32()));
            let mut answers = File::options().create(true).append(true).open(&self.answers).unwrap();
            writeln!(answers, "════\n{gave:?}\n{}", gave.as_ref().map(|gave| gave.answered.words.as_str()).unwrap_or_default()).unwrap();
            gave
        })
    }

    fn keeps(&self) -> bool {
        self.model.keeps()
    }

    fn goes_on<'a>(&'a self, news: &'a News) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move {
            let began = Instant::now();
            let gave = self.model.goes_on(news).await;
            let tokens = gave.as_ref().ok().and_then(|gave| gave.took.as_ref()?.read).unwrap_or(0) as usize;
            self.sent.lock().unwrap().push((tokens, began.elapsed().as_secs_f32()));
            let mut answers = File::options().create(true).append(true).open(&self.answers).unwrap();
            writeln!(answers, "════\n{gave:?}").unwrap();
            gave
        })
    }

    fn ends(&self, key: &str) {
        self.model.ends(key);
    }

    fn takes_tools(&self) -> Option<bool> {
        self.model.takes_tools()
    }

    fn learns_tools(&self) -> Asked<'_, bool> {
        self.model.learns_tools()
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        if std::env::var("TRIAL_COUNT").is_ok_and(|by| by == "fm") {
            return Box::pin(async move { counted_by_fm(text) });
        }
        self.model.count(text)
    }

    fn window(&self) -> Option<usize> {
        self.window.or_else(|| self.model.window())
    }

    fn about(&self) -> Vec<(String, String)> {
        self.model.about()
    }

    fn longest_answer(&self) -> Option<usize> {
        self.model.longest_answer()
    }

    fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        Some(Arc::new(Watched { model: self.model.asked_as(model, reasoning)?, answers: self.answers.clone(), window: self.window, sent: self.sent.clone() }))
    }
}

/// Has trials/long.py lay a task's folder out, or look at it.
fn long(what: &str, task: &str, folder: &Path) -> String {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("trials/long.py");
    let came = Command::new("python3").arg(script).args([what, task]).arg(folder).output().unwrap();
    String::from_utf8_lossy(&came.stdout).trim().to_string() + String::from_utf8_lossy(&came.stderr).trim()
}

/// How many calls there were, and how many of them looked at something again that was looked at more
/// than five calls before: what a model does for what it was told and has no more.
fn looks(files: &dyn Store, agent: &str) -> (usize, usize) {
    let told = |message: &engine::Message| (message.role == Role::Tool).then(|| Called::read(&message.words)).flatten();
    let calls: Vec<String> = files.messages(agent).unwrap().iter().filter_map(told).map(|called| format!("{}({})", called.name, called.input)).collect();
    let is_look = |call: &str| ["files.open", "terminal.run(cat", "terminal.run(sed", "terminal.run(python3 desk.py", "skills.open", "history."].iter().any(|look| call.starts_with(look));
    let again = (0..calls.len()).filter(|n| is_look(&calls[*n]) && (calls[*n].starts_with("history.") || calls[..n.saturating_sub(5)].contains(&calls[*n]))).count();
    (calls.len(), again)
}

fn on_this_machine() -> Settings {
    Settings { base: BASE.into(), model: MODEL.into(), reasoning: "low".into(), temperature: "0.2".into(), ..Settings::default() }
}

/// The model of these settings, or the one that the trial's own variables name.
fn model_of(settings: Settings) -> Arc<dyn Inference> {
    let set = |key: &str| std::env::var(key).ok();
    let settings = set("TRIAL_BASE").map(|base| Settings { base, model: set("TRIAL_MODEL").unwrap_or_default(), ..Settings::default() }).unwrap_or(settings);
    if let Some(line) = set("TRIAL_PROGRAM") {
        let mut words = line.split_whitespace().map(|word| if word == "\"\"" { String::new() } else { word.to_string() });
        let program = Program { file: words.next().unwrap_or_default(), arguments: words.collect(), ..Program::default() };
        return chat::inference(&Settings { program: Some(program), ..settings });
    }
    let calls = set("TRIAL_CALLS").map_or(settings.calls, |calls| Calls::named(&calls).expect("TRIAL_CALLS: tools or words"));
    chat::inference(&Settings { calls, ..settings })
}

#[test]
#[ignore = "asks the model on this machine, for many minutes"]
fn trial() {
    let name = std::env::var("TRIAL").expect("TRIAL: the name of a file in trials/");
    let out = PathBuf::from(std::env::var("TRIAL_OUT").expect("TRIAL_OUT: a folder for what comes of it"));
    let written = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("trials/{name}.md"))).unwrap();
    let mut parts = written.split("\n---\n");
    let head = parts.next().unwrap();
    let value = |key: &str| head.lines().find_map(|line| line.strip_prefix(key)).map(str::trim);
    let agent = std::env::var("TRIAL_AGENT").unwrap_or_else(|_| value("agent:").unwrap().to_string());

    std::fs::create_dir_all(out.join("kept")).unwrap();
    let files = chat::over_shipped(Arc::new(Markdown::new(Arc::new(Disk(out.join("kept"))))));
    // The model on this machine, unless the trial's own settings name another.
    let settings = Some(chat::settings(&files).unwrap()).filter(Settings::is_connected);
    let settings = settings.unwrap_or_else(on_this_machine);
    let set = |key: &str| std::env::var(key).ok();
    let elsewhere = ["TRIAL_PROGRAM", "TRIAL_CALLS", "TRIAL_BASE"].iter().any(|key| set(key).is_some());
    let model = if elsewhere { model_of(settings) } else { chat::inference_of(&files, &chat::Choices::only(settings), &agent).unwrap() };
    let window = set("TRIAL_WINDOW").as_deref().or(value("window:")).map(|window| window.parse().unwrap());
    let sent_until_now: Arc<Mutex<Vec<(usize, f32)>>> = Arc::default();
    let model = Arc::new(Watched { model, window, answers: out.join("answers.txt"), sent: sent_until_now.clone() });
    let machine = StandIn::with_browser(&name);
    let folder = chat::folder::name_of(&chat::agents::agent(&files, &agent).unwrap());
    if out.join("0").is_dir() {
        std::fs::create_dir_all(machine.folder(&folder)).unwrap();
        Command::new("cp").arg("-R").args([out.join("0/."), machine.folder(&folder).into()]).status().unwrap();
    }
    if let Some(task) = value("long:") {
        std::fs::create_dir_all(machine.folder(&folder)).unwrap();
        long("make", task, &machine.folder(&folder));
        // The folder is not empty, and is the agent's all the same.
        chat::agents::settled(&files, &agent, None).unwrap();
    }
    let themes = [("Default", ["light", "dark"]), ("Moss", ["light", "dark"]), ("Terminal", ["dark", "amber"])];
    let themes = Themes::of(themes.map(|(name, variations)| (name.to_string(), variations.map(str::to_string).to_vec())).to_vec());
    let themes = Arc::new(Mutex::new(themes));
    let toolbox = chat::toolbox(themes.clone(), &machine.desk);
    let mut states = Vec::new();
    for (n, request) in parts.enumerate() {
        let request = request.trim();
        if request.starts_with(CLEARED) {
            chat::clear(&files, &agent).unwrap();
        }
        let began = Instant::now();
        let sent = pollster::block_on(chat::send(&files, &toolbox, model.clone(), &agent, request.trim_start_matches(CLEARED).trim(), &chat::Stop::default()));
        let place = out.join((n + 1).to_string());
        let steps: String = sent.steps.iter().map(|(what, text)| format!("\n════ {what}\n{text}\n")).collect();
        std::fs::write(place.with_extension("md"), steps).unwrap();
        Command::new("cp").arg("-R").args([&machine.folder(&folder), &place]).status().unwrap();
        let times = |step: &str| sent.steps.iter().filter(|(what, _)| what.ends_with(step)).count();
        println!("request {}: {:?} in {} s, {} model calls, summed up {} times\n{}\n", n + 1, sent.state(), began.elapsed().as_secs(), times("prompt"), times("summed up"), sent.reply.as_deref().unwrap_or_default());
        states.push(sent.state());
        if sent.state() != RequestState::Replied {
            println!("{:?}", sent.reply);
            break;
        }
    }
    let every = sent_until_now.lock().unwrap().clone();
    let (tokens, most) = (every.iter().map(|(tokens, _)| tokens).sum::<usize>(), every.iter().map(|(tokens, _)| *tokens).max().unwrap_or(0));
    let ((calls, again), seconds) = (looks(files.as_ref(), &agent), every.iter().map(|(_, seconds)| seconds).sum::<f32>());
    println!("in all: {} prompts, {tokens} tokens sent, the longest {most}, {calls} calls, {again} looked at again, the model took {seconds:.0} s", every.len());
    if let Some(task) = value("long:") {
        println!("{task}: {}", long("check", task, &machine.folder(&folder)));
    }
    println!("the theme shown: {}", themes.lock().unwrap().current());
    // (The machine ends once nobody can ask it any more.)
    drop(toolbox);
    machine.end();
    assert!(states.iter().all(|state| *state == RequestState::Replied));
}
