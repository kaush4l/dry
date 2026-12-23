//! Talking while the work goes on, with models that are scripts: each test says exactly what is said
//! at which moment. Everything runs on one thread. The same tests run as wasm:
//! `cargo test --target wasm32-unknown-unknown`.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use engine::inference::Asked;
use engine::tool::at_once;
use engine::{EngineSpec, Error, Inference, Markdown, Memory, Part, Picture, Role, Store, Tool, read};
use futures_util::FutureExt;
use talk::speaker::Act;
use talk::{Doing, Heard, Shown, Speaks, Talk};

// In wasm, the test attribute is the browser runner's.
#[cfg(target_family = "wasm")]
use wasm_bindgen_test::wasm_bindgen_test as test;

const REACT: &str = include_str!("../../../crates/chat/shipped/responses/React.md");
const WORKER: &str = "---\ntools: write, talk\n---\nDo the work.\n";

/// What happens while the model writes one answer, and the answer.
type Turn = (Box<dyn Fn() + Send + Sync>, &'static str);

struct Script {
    turns: Mutex<VecDeque<Turn>>,
    prompts: Mutex<Vec<String>>,
}

impl Inference for Script {
    fn ask<'a>(&'a self, prompt: &'a str, _picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        self.prompts.lock().unwrap().push(prompt.to_string());
        let next = self.turns.lock().unwrap().pop_front();
        Box::pin(async move {
            let (meanwhile, answer) = next.ok_or_else(|| Error::Model("the script has no answers left".into()))?;
            meanwhile();
            Ok(answer.to_string())
        })
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// A speaker that says these words, one after another; without the last one it is still speaking.
struct Says(&'static [&'static str], bool);

impl Speaks for Says {
    fn speak<'a>(&'a self, _prompt: &'a str, each: &'a mut dyn FnMut(&str)) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move {
            self.0.iter().for_each(|word| each(word));
            if self.1 {
                std::future::pending::<()>().await;
            }
            Ok(self.0.concat())
        })
    }
}

struct Ran {
    talk: Talk,
    ended: Result<String, Error>,
    prompts: Vec<String>,
    written: Vec<String>,
    store: Arc<dyn Store>,
}

/// Runs the worker through these turns; each is given the talk, to say something in the middle.
fn run(turns: Vec<(fn(&Talk), &'static str)>) -> Ran {
    let store: Arc<dyn Store> = Arc::new(Markdown::new(Arc::new(Memory::of([("responses/React.md", REACT), ("agents/worker/agent.md", WORKER)]))));
    let spec: EngineSpec = read(store.as_ref(), "worker").unwrap();
    let talk = Talk::default();
    let turns = turns.into_iter().map(|(meanwhile, answer)| {
        let talk = talk.clone();
        (Box::new(move || meanwhile(&talk)) as Box<dyn Fn() + Send + Sync>, answer)
    });
    let model = Arc::new(Script { turns: Mutex::new(turns.collect()), prompts: Mutex::default() });
    let written: Arc<Mutex<Vec<String>>> = Arc::default();
    let writes = written.clone();
    let write = Tool {
        name: "write".into(),
        description: "Writes a file.".into(),
        args: vec!["name".into()],
        call: at_once(move |name| {
            writes.lock().unwrap().push(name.to_string());
            Ok(format!("wrote {name}"))
        }),
    };
    // These models never make it wait, so one look runs it to its end, in a browser too.
    let ended = talk.work(spec, model.clone(), store.clone(), vec![Part::Tool(write)], "Write a, b and c").now_or_never().expect("a script waits for nothing");
    let (prompts, written) = (model.prompts.lock().unwrap().clone(), written.lock().unwrap().clone());
    Ran { talk, ended, prompts, written, store }
}

fn nothing(_: &Talk) {}

fn person_in(ran: &Ran) -> Vec<String> {
    ran.store.messages("worker").unwrap().into_iter().filter(|message| message.role == Role::Person).map(|message| message.words).collect()
}

#[test]
fn a_correction_said_while_the_model_writes_is_read_before_the_next_action() {
    let ran = run(vec![
        (nothing, "think [a]\nact [write(a)]"),
        (|talk| assert!(talk.tell("Not b")), "think [b]\nact [write(b)]"),
        (nothing, "think [c instead]\nact [write(c)]"),
        (nothing, "think [done]\nact [reply(a and c)]"),
    ]);
    assert_eq!(ran.ended.unwrap(), "a and c");
    assert_eq!(ran.written, ["a", "c"], "b was asked for before the correction was read, so it is not written");
    assert!(!ran.prompts[1].contains("- Not b"));
    assert!(ran.prompts[2].contains("- Not b") && ran.prompts[3].contains("- Not b"));
}

#[test]
fn a_reply_waits_until_what_was_just_said_is_read() {
    let ran = run(vec![
        (|talk| assert!(talk.tell("And d")), "think [done]\nact [reply(done)]"),
        (nothing, "think [d too]\nact [write(d)]"),
        (nothing, "think [done]\nact [reply(d as well)]"),
    ]);
    assert_eq!(ran.ended.as_ref().unwrap(), "d as well");
    assert_eq!(person_in(&ran), ["Write a, b and c", "And d"], "kept in the history once, in order");
    assert!(!ran.talk.tell("Too late"), "after the reply the words are given back, to begin a new request");
}

#[test]
fn a_question_the_speaker_answers_holds_nothing_up() {
    let ask = |talk: &Talk| {
        let heard = talk.heard(&Says(&["ans", "wer: one ", "of three"], false), "How far?").now_or_never().unwrap().unwrap();
        assert_eq!(heard, Heard { act: Act::Answer, words: "one of three".into() });
    };
    let ran = run(vec![(nothing, "think [a]\nact [write(a)]"), (ask, "think [b]\nact [write(b)]"), (nothing, "think [done]\nact [reply(ok)]")]);
    assert_eq!(ran.written, ["a", "b"]);
    assert_eq!(person_in(&ran), ["Write a, b and c", "How far?"]);
    assert!(ran.prompts.iter().all(|prompt| !prompt.contains("one of three")), "what the speaker said is not kept");
}

#[test]
fn a_correction_the_speaker_takes_for_a_question_still_reaches_the_worker() {
    let misheard = |talk: &Talk| drop(talk.heard(&Says(&["answer: The work goes on."], false), "Not c").now_or_never());
    let ran = run(vec![(misheard, "think [a]\nact [write(a)]"), (nothing, "think [done]\nact [reply(ok)]")]);
    assert!(ran.prompts[1].contains("- Not c (answered for you"));
}

#[test]
fn a_speaker_cut_off_in_the_middle_leaves_the_words_with_the_worker_and_says_what_was_heard() {
    let talk = Talk::default();
    let cut = talk.heard(&Says(&["pass: I'll", " tell"], true), "Skip b").now_or_never();
    assert!(cut.is_none(), "it still speaks, and is cut off here");
    assert_eq!(talk.inbox.letters().unread, ["Skip b"]);
    assert_eq!(talk.lines().last().unwrap().shown, Shown::CutOff("I'll tell".into()));
}

#[test]
fn a_speaker_cut_off_before_its_first_word_does_nothing_and_the_words_stay() {
    let talk = Talk::default();
    assert!(talk.heard(&Says(&["st"], true), "Stop?").now_or_never().is_none());
    assert!(!talk.stop.is_set());
    assert_eq!(talk.inbox.letters().unread, ["Stop?"]);
}

#[test]
fn a_worker_that_acts_before_the_speaker_has_answered_reads_the_words_itself() {
    let slow = |talk: &Talk| drop(talk.heard(&Says(&["ans"], true), "How far?").now_or_never());
    let ran = run(vec![(slow, "think [a]\nact [write(a)]"), (nothing, "think [say it]\nact [talk.say(none yet), write(a)]"), (nothing, "think [done]\nact [reply(ok)]")]);
    assert_eq!(ran.written, ["a"]);
    assert!(ran.talk.lines().iter().any(|line| line.shown == Shown::Told("none yet".into())));
}

#[test]
fn a_speakers_answer_that_cannot_be_read_is_passed_on() {
    let talk = Talk::default();
    let heard = talk.heard(&Says(&["Sure, will do!"], false), "Skip b").now_or_never().unwrap().unwrap();
    assert_eq!((heard.act, talk.inbox.letters().unread), (Act::Pass, vec!["Skip b".to_string()]));
}

#[test]
fn a_stop_from_the_speaker_ends_the_work_before_its_next_step() {
    let stop = |talk: &Talk| drop(talk.heard(&Says(&["stop: Stopping."], false), "Stop it").now_or_never().unwrap().unwrap());
    let ran = run(vec![(nothing, "think [a]\nact [write(a)]"), (stop, "think [b]\nact [write(b)]"), (nothing, "never asked")]);
    assert!(matches!(ran.ended, Err(Error::Stopped(_))));
    assert_eq!(ran.talk.work_now().doing, Doing::Stopped);
    assert_eq!(ran.written, ["a"]);
}

#[test]
fn how_the_work_stands_is_told_without_a_model() {
    let look = |talk: &Talk| {
        let work = talk.work_now();
        assert_eq!((work.steps, work.doing.clone()), (2, Doing::Thinking));
        assert_eq!(work.line(work.began + 3000), "I write a first. Step 2, 3 s.");
        assert_eq!(work.done, ["write(a) → wrote a"]);
    };
    let ran = run(vec![(nothing, "think [I write a first.]\nact [write(a)]"), (look, "think [done]\nact [reply(ok)]")]);
    ran.ended.unwrap();
}

#[test]
fn what_a_model_says_before_the_keys_is_told_as_what_it_does() {
    let ran = run(vec![(nothing, "Writing a first.\n\nthink [short]\nact [write(a)]"), (nothing, "think [All is done.]\nact [reply(ok)]")]);
    let means: Vec<Shown> = ran.talk.lines().into_iter().map(|line| line.shown).filter(|shown| matches!(shown, Shown::Means(_))).collect();
    assert_eq!(means, [Shown::Means("Writing a first.".into()), Shown::Means("All is done.".into())]);
}

#[test]
fn words_nobody_read_before_a_stop_are_given_back_for_a_new_request() {
    let speaks_and_stops = |talk: &Talk| {
        talk.tell("Then do d");
        talk.stop.now();
    };
    let ran = run(vec![(speaks_and_stops, "think [a]\nact [write(a)]")]);
    assert!(ran.ended.is_err());
    assert!(ran.talk.lines().iter().any(|line| line.shown == Shown::TooLate("Then do d".into())));
    assert!(!ran.talk.tell("And e"), "nobody reads here any more");
}

/// Fails after its first words, as a server does that goes away.
struct Breaks;

impl Speaks for Breaks {
    fn speak<'a>(&'a self, _prompt: &'a str, each: &'a mut dyn FnMut(&str)) -> Asked<'a, Result<String, Error>> {
        each("answer: Two of");
        Box::pin(async { Err(Error::Model("gone".into())) })
    }
}

#[test]
fn a_question_whose_answer_broke_off_is_the_workers_again() {
    let talk = Talk::default();
    let heard = talk.heard(&Breaks, "How far?").now_or_never().unwrap();
    assert!(heard.is_err());
    assert_eq!(talk.inbox.letters().unread, ["How far?"]);
}

#[test]
fn the_speaker_is_told_of_a_failure_however_long_ago_it_was() {
    let mut work = talk::Work::default();
    work.did("write(a) → error: the disk is full");
    (0..9).for_each(|n| work.did(&format!("write({n}) → wrote {n}")));
    assert!(work.facts(0, &[]).contains("- write(a) → error: the disk is full"), "{}", work.facts(0, &[]));
}
