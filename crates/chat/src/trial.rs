//! trial.rs: gives an agent real requests with the model on this machine, and keeps what came of
//! them for a person to read. It takes many minutes, so it runs only when asked for:
//!
//! ```text
//! TRIAL=maintain TRIAL_OUT=/tmp/maintain cargo test -p chat -- --ignored --nocapture trial
//!
//! trials/{TRIAL}.md   agent: builder          who is asked
//!                     window: 16384           a model that reads no more than this, when said
//!                     ---                     then the requests, one after the other; one that
//!                     {a request}             begins with `(new chat)` has the chat cleared first
//! TRIAL_OUT/kept/         agents, chats and settings, as the app keeps them; what is there before
//!                         the trial is used, so an agent of one's own can be tried
//! TRIAL_OUT/0/            the agent's folder before it, when the trial goes on from a finished build
//! TRIAL_OUT/answers.txt   each answer to the letter, as soon as it comes
//! TRIAL_OUT/{n}.md        the steps of request n: every prompt, answer and call
//! TRIAL_OUT/{n}/          the agent's folder after it
//! ```

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Instant;

use engine::files::Disk;
use engine::inference::{Asked, Picture};
use engine::{Error, Inference, Markdown};

use crate::building::tools;
use crate::stand_in::StandIn;
use crate::{self as chat, RequestState, Settings};

const CLEARED: &str = "(new chat)";
const BASE: &str = "http://127.0.0.1:8873/v1";
const MODEL: &str = "Muse-Glimmer-1.5-30B-oQ4e-q4q8";

/// The model asked, perhaps as one that reads less, with each of its answers written down.
struct Watched {
    model: Arc<dyn Inference>,
    window: Option<usize>,
    answers: PathBuf,
}

impl Inference for Watched {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move {
            let answer = self.model.ask(prompt, picture).await;
            let mut answers = File::options().create(true).append(true).open(&self.answers).unwrap();
            writeln!(answers, "════\n{answer:?}\n{}", answer.as_deref().unwrap_or_default()).unwrap();
            answer
        })
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        self.model.count(text)
    }

    fn window(&self) -> Option<usize> {
        self.window.or_else(|| self.model.window())
    }

    fn about(&self) -> Vec<(String, String)> {
        self.model.about()
    }

    fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        Some(Arc::new(Watched { model: self.model.asked_as(model, reasoning)?, answers: self.answers.clone(), window: self.window }))
    }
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
    let settings = settings.unwrap_or(Settings { base: BASE.into(), model: MODEL.into(), reasoning: "low".into(), temperature: "0.2".into(), ..Settings::default() });
    let model = chat::inference_of(&files, &chat::Choices::only(settings), &agent).unwrap();
    let window = value("window:").map(|window| window.parse().unwrap());
    let model = Arc::new(Watched { model, window, answers: out.join("answers.txt") });
    let machine = StandIn::with_browser(&name);
    let folder = chat::folder::name_of(&chat::agents::agent(&files, &agent).unwrap());
    if out.join("0").is_dir() {
        std::fs::create_dir_all(machine.folder(&folder)).unwrap();
        Command::new("cp").arg("-R").args([out.join("0/."), machine.folder(&folder).into()]).status().unwrap();
    }
    for (n, request) in parts.enumerate() {
        let request = request.trim();
        if request.starts_with(CLEARED) {
            chat::clear(&files, &agent).unwrap();
        }
        let began = Instant::now();
        let sent = pollster::block_on(chat::send(&files, &tools(&machine), model.clone(), &agent, request.trim_start_matches(CLEARED).trim(), &chat::Stop::default()));
        let place = out.join((n + 1).to_string());
        let steps: String = sent.steps.iter().map(|(what, text)| format!("\n════ {what}\n{text}\n")).collect();
        std::fs::write(place.with_extension("md"), steps).unwrap();
        Command::new("cp").arg("-R").args([&machine.folder(&folder), &place]).status().unwrap();
        let times = |step: &str| sent.steps.iter().filter(|(what, _)| what.ends_with(step)).count();
        println!("request {}: {:?} in {} s, {} model calls, summed up {} times\n{}\n", n + 1, sent.state(), began.elapsed().as_secs(), times("prompt"), times("summed up"), sent.reply.as_deref().unwrap_or_default());
        assert_eq!(sent.state(), RequestState::Replied);
    }
    machine.end();
}
