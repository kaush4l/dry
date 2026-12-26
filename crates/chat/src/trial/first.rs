//! trial/first.rs: what every one that ships is told before it has done anything, and with every skill it has
//! open; and what a model does first with a small request.
//!
//! ```text
//! TRIAL_OUT=/tmp/first cargo test -p chat first_prompts -- --ignored --nocapture
//!     TRIAL_OUT/{name}.txt, and the tokens of each as `fm count-tokens` counts them (letters by four without it)
//! TRIAL_PROGRAM='fm respond --no-stream --greedy --model system' TRIAL_COUNT=fm TRIAL_WINDOW=8192 TRIAL_OUT=/tmp/ten \
//!   cargo test -p chat first_answers -- --ignored --nocapture
//!     trials/first.txt has the requests, and what a right first answer to each calls
//! ```

use std::collections::VecDeque;

use engine::ReactEngine;
use engine::tool::split_call;

use super::*;
use crate::roles::{SUPER_AGENT, worker};

/// Answers as it was told to, and keeps what it was asked.
struct Records {
    answers: Mutex<VecDeque<String>>,
    asked: Mutex<Vec<String>>,
}

impl Inference for Records {
    fn ask<'a>(&'a self, prompt: &'a str, _picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        self.asked.lock().unwrap().push(prompt.to_string());
        let answer = self.answers.lock().unwrap().pop_front().ok_or_else(|| Error::Stopped("that is all".into()));
        Box::pin(async move { answer })
    }

    fn window(&self) -> Option<usize> {
        Some(131_072)
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// The first prompt, and the one after every skill was opened.
fn prompts_of(files: &Arc<dyn Store>, machine: &StandIn, name: &str, is_role: bool) -> Vec<String> {
    let model = Arc::new(Records { answers: Mutex::default(), asked: Mutex::default() });
    let mut engine = if is_role {
        ReactEngine::new(worker(files, &format!("role-{name}"), name, &[]).unwrap(), model.clone(), files.clone(), &tools(machine)).unwrap()
    } else {
        chat::engine(files, &tools(machine), name, model.clone()).unwrap()
    };
    let opens = engine.skills.skills.iter().map(|skill| format!("skills.open({})", skill.name)).collect::<Vec<_>>().join(", ");
    model.answers.lock().unwrap().push_back(format!("think [x]\nact [{opens}]"));
    let _ = pollster::block_on(engine.run("Make it so."));
    let asked = model.asked.lock().unwrap().clone();
    asked
}

fn length(text: &str) -> usize {
    counted_by_fm(text).unwrap_or(text.chars().count() / 4)
}

#[test]
#[ignore = "counts with the tokenizer on this machine"]
fn first_prompts() {
    let out = PathBuf::from(std::env::var("TRIAL_OUT").expect("TRIAL_OUT: a folder for the prompts"));
    std::fs::create_dir_all(&out).unwrap();
    let files = crate::tests::store();
    let machine = StandIn::with_browser("first");
    let agents = chat::agents(&files).into_iter().map(|name| (name, false));
    let roles = files.names(crate::roles::KIND).unwrap().into_iter().filter(|name| name != SUPER_AGENT && name != "summary").map(|name| (name, true));
    for (name, is_role) in agents.chain(roles).collect::<Vec<_>>() {
        let prompts = prompts_of(&files, &machine, &name, is_role);
        let kind = if is_role { "role" } else { "agent" };
        for (n, prompt) in prompts.iter().enumerate() {
            std::fs::write(out.join(format!("{kind}-{name}-{}.txt", n + 1)), prompt).unwrap();
        }
        println!("{kind} {name:<9} first {:>6}, with every skill open {:>6}", length(&prompts[0]), prompts.get(1).map_or(0, |prompt| length(prompt)));
    }
    machine.end();
}

#[test]
#[ignore = "asks the model on this machine, or the program that TRIAL_PROGRAM names"]
fn first_answers() {
    let out = PathBuf::from(std::env::var("TRIAL_OUT").expect("TRIAL_OUT: a folder for the answers"));
    std::fs::create_dir_all(&out).unwrap();
    let written = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("trials/first.txt")).unwrap();
    let machine = StandIn::with_browser("answers");
    let window = std::env::var("TRIAL_WINDOW").ok().map(|window| window.parse().unwrap());
    let model = Arc::new(Watched { model: model_of(on_this_machine()), window, answers: out.join("answers.txt"), sent: Arc::default() });
    let (mut right, mut all) = (0, 0);
    for line in written.lines().filter(|line| !line.starts_with('#') && !line.is_empty()) {
        let (wanted, request) = line.split_once(": ").expect("what is right: the request");
        let files = crate::tests::store();
        let mut engine = chat::engine(&files, &tools(&machine), "chat", model.clone()).unwrap();
        engine.quest.text = request.to_string();
        let prompt = pollster::block_on(engine.prompt());
        let began = Instant::now();
        let answer = pollster::block_on(model.ask_within(&prompt, None, Some(1_966))).map_or_else(|problem| problem.to_string(), |answer| answer.words);
        let spec = &engine.response.spec;
        let read = spec.parse(engine.response.format.as_ref(), &answer);
        let calls: Vec<(String, String)> = read.as_ref().map(|answer| answer.get("act").iter().filter_map(|call| split_call(call)).collect()).unwrap_or_default();
        let wrong = wrong_in(wanted, &calls, read.is_ok());
        all += 1;
        right += usize::from(wrong.is_empty());
        println!("{} {} calls {:>5.1} s  {request}\n     {}  {}", if wrong.is_empty() { "right" } else { "WRONG" }, calls.len(), began.elapsed().as_secs_f32(), calls.iter().map(|(name, input)| format!("{name}({})", input.chars().take(60).collect::<String>().replace('\n', " / "))).collect::<Vec<_>>().join(", "), wrong.join("; "));
        std::fs::write(out.join(format!("{all}.txt")), format!("{prompt}\n\n════\n{answer}\n")).unwrap();
    }
    println!("{right} of {all} right");
    machine.end();
}

/// `theme | app`: a goal is written and one of these skills is opened. `reply`: answered at once.
fn wrong_in(wanted: &str, calls: &[(String, String)], is_read: bool) -> Vec<&'static str> {
    let called = |name: &str| calls.iter().any(|(called, _)| called == name);
    let opens: Vec<&str> = calls.iter().filter(|(name, _)| name == "skills.open").flat_map(|(_, input)| input.split(',').map(str::trim)).collect();
    let mut wrong = Vec::new();
    if !is_read {
        wrong.push("not in the form");
    }
    if wanted == "reply" {
        if calls.len() != 1 || !called("reply") {
            wrong.push("a reply alone would do");
        }
        return wrong;
    }
    if !called("goal.write") {
        wrong.push("no goal");
    }
    if !wanted.split(" | ").any(|skill| opens.contains(&skill)) {
        wrong.push("the skill it needs was not opened");
    }
    if called("reply") {
        wrong.push("a reply beside work that is not done");
    }
    wrong
}
