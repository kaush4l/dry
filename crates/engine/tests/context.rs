//! What of a long piece of work stands in the prompt: the goal, the last actions as many as there is room
//! for, what is open; and that no prompt is ever longer than the model can read, whatever is done.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use engine::inference::{Asked, Picture};
use engine::message::Role;
use engine::tool::{Tool, at_once};
use engine::{Answered, Artifact, EngineSpec, Error, Files, Free, Inference, Live, Markdown, Memory, Part, ReactEngine, Toolbox, read};

const REACT: &str = include_str!("../../chat/shipped/responses/React.md");

/// Counts as a model's tokenizer does, about: a token for four letters of a word, for each digit, and for
/// each mark; so numbers and marks take much more room than words.
fn tokens(text: &str) -> usize {
    let (mut count, mut letters) = (0, 0);
    for letter in text.chars() {
        if letter.is_alphabetic() {
            letters += 1;
            count += usize::from(letters % 4 == 1);
        } else {
            letters = 0;
            count += usize::from(letter != ' ');
        }
    }
    count
}

/// A model that says what `next` gives for each prompt, and keeps every prompt it was sent.
struct Model {
    window: usize,
    next: Mutex<Box<dyn FnMut(&str) -> String + Send>>,
    sent: Mutex<Vec<String>>,
    /// An answer longer than it may be is cut off.
    most: AtomicUsize,
}

impl Inference for Model {
    fn ask<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move { Ok((self.next.lock().unwrap())(prompt)) })
    }

    fn ask_within<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>, most: Option<usize>) -> Asked<'a, Result<Answered, Error>> {
        self.most.store(most.unwrap_or(0), Ordering::Relaxed);
        self.sent.lock().unwrap().push(prompt.to_string());
        Box::pin(async move {
            let words = self.ask(prompt, None).await?;
            Ok(Answered { is_cut: most.is_some_and(|most| tokens(&words) >= most), words })
        })
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        Box::pin(async move { Some(tokens(text)) })
    }

    fn window(&self) -> Option<usize> {
        Some(self.window)
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// Files that are open in the prompt, each as long as it was opened: `(number, characters)`.
#[derive(Clone, Default)]
struct Desk(Arc<Mutex<OnTheDesk>>);

#[derive(Default)]
struct OnTheDesk {
    open: Vec<(usize, usize)>,
    opened: usize,
    most: Option<usize>,
    free: Free,
}

impl Desk {
    fn shown(&self) -> Vec<(usize, usize)> {
        let state = self.0.lock().unwrap();
        let mut left = state.most.unwrap_or(usize::MAX);
        state.open.iter().rev().take_while(|(_, long)| left.checked_sub(*long).map(|less| left = less).is_some()).copied().collect()
    }

    fn part(&self) -> Part {
        let (opens, reads, grows) = (self.clone(), self.clone(), self.clone());
        let open = at_once(move |long| {
            let long: usize = long.parse().map_err(|_| "a number")?;
            let free = opens.0.lock().unwrap().free.clone();
            // (Room may be made by closing one of these.)
            free.take(&format!("a file of {long}"), long)?;
            let mut state = opens.0.lock().unwrap();
            let number = state.opened;
            state.opened += 1;
            state.open.push((number, long));
            Ok(format!("opened {number}"))
        });
        // Something else than the model writes in it, with nobody asked whether there is room.
        let grow = at_once(move |by| {
            grows.0.lock().unwrap().open.iter_mut().for_each(|(_, long)| *long += by.parse::<usize>().unwrap_or(0));
            Ok("grown".into())
        });
        let read = at_once(move |name| if reads.shown().iter().any(|(number, _)| name == format!("file {number}")) { Ok("read".into()) } else { Err("it is not open".into()) });
        let tool = |name: &str, args: &[&str], call| Part::Tool(Tool::new(name, "Of a file.", args, call));
        Artifact { name: "desk".into(), description: "Files.".into(), parts: vec![tool("open", &["long: number"], open), tool("read", &["name"], read), tool("grow", &["long"], grow)], context: Some(Arc::new(self.clone())) }.into()
    }
}

impl Live for Desk {
    fn context(&self) -> String {
        self.shown().iter().map(|(number, long)| format!("### file {number}\n{}", "a1 = b; ".repeat(long / 8))).collect::<Vec<_>>().join("\n")
    }
    fn held(&self) -> Vec<(String, usize)> {
        self.shown().iter().map(|(number, long)| (format!("file {number}"), *long)).collect()
    }
    fn fits(&self, characters: Option<usize>) {
        self.0.lock().unwrap().most = characters;
    }
    fn takes_from(&self, free: &Free) {
        self.0.lock().unwrap().free = free.clone();
    }
    fn stands(&self) -> bool {
        !self.0.lock().unwrap().open.is_empty()
    }
    fn closes(&self, name: &str) -> bool {
        let mut state = self.0.lock().unwrap();
        let Some(at) = state.open.iter().position(|(number, _)| name == format!("file {number}")) else { return false };
        let (_, long) = state.open.remove(at);
        state.free.give(long);
        true
    }
    fn close_all(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().open).iter().map(|(number, _)| format!("file {number}")).collect()
    }
}

const HELPER: &str = "---\ntools: say, desk\nskills: small, large\n---\nYou help.\n";
/// The same, with every tool behind a skill.
const BY_SKILL: &str = "---\ntools: by skill\nskills: small, large, talking, filing, everything\nwithout: desk.grow\n---\nYou help.\n";

const TALKING: &str = "---\ndescription: Say words.\ntools: say\n---\n";
const FILING: &str = "---\ndescription: Open files.\ntools: desk\n---\nOpen one at a time.\n\nAn example, from another task:\nthink [I open it.]\nact [desk.open(80)]\n";
const EVERYTHING: &str = "---\ndescription: All of it.\ntools: say, desk\n---\nThis takes the most.\n";

/// The files of an agent with a small skill and a large one, and `more` in the file of its request.
fn files(more: &str) -> Arc<dyn Files> {
    let skill = |long: usize| format!("---\ndescription: How it is done.\n---\n{}\n", "Do it well. ".repeat(long / 12));
    let (small, large, cycle) = (skill(1_200), skill(9_000), format!("---\n{more}---\n"));
    Arc::new(Memory::of([("responses/React.md", REACT), ("skills/small.md", &small), ("skills/large.md", &large), ("skills/talking.md", TALKING), ("skills/filing.md", FILING), ("skills/everything.md", EVERYTHING), ("agents/helper/agent.md", HELPER), ("cycles/request.md", &cycle)]))
}

fn engine(files: &Arc<dyn Files>, window: usize, next: impl FnMut(&str) -> String + Send + 'static) -> (ReactEngine, Arc<Model>) {
    let spec: EngineSpec = read(&Markdown::new(files.clone()), "helper").unwrap();
    let model = Arc::new(Model { window, next: Mutex::new(Box::new(next)), sent: Mutex::default(), most: AtomicUsize::default() });
    // `say(1200, word)` gives back that many letters.
    let say = Tool::new("say", "Says a word often.", &["long: number", "word"], at_once(|input| {
        let (long, word) = input.split_once(", ").ok_or("say(long, word)")?;
        Ok(format!("{word} ").repeat(long.parse::<usize>().map_err(|_| "a number")?.div_ceil(word.len() + 1)))
    }));
    let engine = ReactEngine::new(spec, model.clone(), Arc::new(Markdown::new(files.clone())), &Toolbox::of([say.into(), Desk::default().part()])).unwrap();
    assert_eq!(engine.refused, None);
    (engine, model)
}

/// Answers that make these calls, one after the other, an answer each.
fn script(calls: Vec<String>) -> impl FnMut(&str) -> String + Send {
    let mut calls = calls.into_iter();
    move |_| format!("think [go]\nact [{}]", calls.next().expect("the script goes on"))
}

fn run(files: &Arc<dyn Files>, window: usize, said: &str, calls: Vec<String>) -> (ReactEngine, Vec<String>) {
    let (mut engine, model) = engine(files, window, script(calls));
    pollster::block_on(engine.run(said)).unwrap();
    let sent = model.sent.lock().unwrap().clone();
    (engine, sent)
}

/// What stands under a title; nothing where the prompt has it not.
fn section<'a>(prompt: &'a str, title: &str) -> &'a str {
    prompt.split(&format!("\n# {title}\n")).nth(1).map_or("", |after| after.split("\n\n# ").next().unwrap().trim_end())
}

/// The numbers of the notes that stand among the calls: `12 say(20, note7x) → …`.
fn stand(prompt: &str) -> Vec<usize> {
    section(prompt, "Done so far").lines().filter_map(|line| line.split_once(" say(")?.1.split_once("note")?.1.split_once('x')?.0.parse().ok()).collect()
}

/// The notes whose results stand open.
fn results(prompt: &str) -> Vec<usize> {
    prompt.lines().filter_map(|line| line.strip_prefix("## result ")?.split_once("note")?.1.split_once('x')?.0.parse().ok()).collect()
}

fn notes(numbers: std::ops::Range<usize>, long: usize) -> Vec<String> {
    numbers.map(|n| format!("say({long}, note{n}x)")).collect()
}

fn with(calls: Vec<String>, first: &str) -> Vec<String> {
    std::iter::once(first.to_string()).chain(calls).chain(["reply(Done.)".to_string()]).collect()
}

fn told(engine: &ReactEngine, call: &str) -> String {
    engine.history.messages.iter().find(|message| message.role == Role::Tool && message.words.starts_with(call)).unwrap_or_else(|| panic!("no {call}")).words.clone()
}

#[test]
fn a_goal_is_a_section_of_its_own_and_what_only_sees_to_the_prompt_has_no_line() {
    let (_, sent) = run(&files(""), 32_768, "Paint the boat.", with(vec!["skills.open(small)".into(), "goal.write(<<<\nA red boat, dry.\nDone: the first coat.\n>>>)".into()], "goal.write(A red boat, small)"));
    assert!(!sent[0].contains("# Goal\n") && section(&sent[0], "Now").contains("there is no goal yet"), "{}", sent[0]);
    assert_eq!((section(&sent[1], "Goal"), section(&sent[1], "Asked")), ("A red boat, small", "Paint the boat."));
    assert!(section(&sent[2], "Open").contains("## small\nDo it well.") && section(&sent[2], "Now").contains("small is open now"), "{}", sent[2]);
    assert_eq!((section(&sent[3], "Goal"), section(&sent[3], "Done so far")), ("A red boat, dry.\nDone: the first coat.", ""));
}

#[test]
fn a_reached_goal_is_cleared_with_all_that_is_open_and_the_next_request_starts_clean() {
    let files = files("");
    let calls = with(["skills.open(small)".into(), "desk.open(800)".into()].into_iter().chain(notes(0..3, 20)).collect(), "goal.write(A red boat)");
    let (first, _) = run(&files, 32_768, "Paint the boat.", calls);
    assert!(first.skills.opened().is_empty());
    let (_, sent) = run(&files, 32_768, "And the oars?", vec!["reply(They too.)".into()]);
    assert_eq!((section(&sent[0], "Goal"), section(&sent[0], "Open"), section(&sent[0], "Done so far")), ("", "", ""));
    assert_eq!(section(&sent[0], "Said before"), "person: Paint the boat.\nyou: Done.");
    let kept = files.read("agents/helper/history.jsonl").unwrap().unwrap();
    assert!(kept.contains("note2x") && kept.contains("goal.clear() → reached, so the engine cleared it; closed"), "{kept}");
}

/// Written before 2026-12-25: a goal that opened skills, and one that the model cleared.
#[test]
fn a_history_from_before_is_read_back_as_it_was() {
    let old = |lines: &[&str]| {
        let files = files("");
        let store = Markdown::new(files.clone());
        let messages: Vec<engine::Message> = lines.iter().map(|line| engine::Message::now(Role::Tool, *line)).collect();
        engine::Store::append(&store, "helper", &messages).unwrap();
        run(&files, 32_768, "Go on.", vec!["reply(Done.)".into()]).1.remove(0)
    };
    let stands = old(&["goal.write(A red boat, small) → written; opened small"]);
    assert_eq!(section(&stands, "Goal"), "A red boat");
    assert!(section(&stands, "Open").contains("## small\n") && section(&stands, "Now").contains("before the person said"), "{stands}");
    let cleared = old(&["goal.write(A red boat, small) → written; opened small", "say(20, note1x) → note1x", "goal.clear() → cleared; closed small"]);
    assert_eq!((section(&cleared, "Goal"), section(&cleared, "Open"), section(&cleared, "Done so far")), ("", "", ""));
}

#[test]
fn a_goal_that_waits_for_an_answer_stays_and_the_next_request_is_told_it_is_from_before() {
    let files = files("");
    run(&files, 32_768, "Paint the boat.", vec!["goal.write(A red boat), skills.open(small)".into(), "say(20, note1x)".into(), "reply(Red or blue?)".into()]);
    let (_, sent) = run(&files, 32_768, "Blue.", vec!["goal.write(A blue boat)".into(), "reply(Done.)".into()]);
    assert_eq!(section(&sent[0], "Goal"), "A red boat");
    assert!(section(&sent[0], "Now").contains("before the person said"), "{}", sent[0]);
    assert!(stand(&sent[0]) == [1] && sent[0].contains("## small\n"), "the work goes on where it was");
    assert_eq!(section(&sent[1], "Goal"), "A blue boat");
}

#[test]
fn as_many_of_the_last_calls_stand_there_as_the_window_has_room_for() {
    for (window, most) in [(8_192, 5), (32_768, 10), (131_072, 15), (1_048_576, 15)] {
        let (_, sent) = run(&files(""), window, "Go.", with(notes(0..40, 20), "goal.write(All of them)"));
        let every: Vec<usize> = sent.iter().map(|prompt| stand(prompt).len()).collect();
        assert!(every.iter().skip(most + 2).all(|stands| *stands == most), "{window}: {every:?}");
        assert_eq!(stand(sent.last().unwrap()), (40 - most..40).collect::<Vec<_>>(), "the newest, and none left out between them");
    }
}

#[test]
fn what_one_answer_did_stands_there_whole_until_it_was_read() {
    let many = notes(0..12, 20).join(", ");
    let (_, sent) = run(&files(""), 8_192, "Go.", with(vec![many, "say(20, note12x)".into()], "goal.write(All of them)"));
    assert_eq!((stand(&sent[2]), stand(&sent[3])), ((0..12).collect(), (8..13).collect()));
}

/// Said in the prompt before it leaves, so that the next answer can keep what it told; not when the goal was
/// written after it.
#[test]
fn before_a_call_leaves_the_model_is_told_to_write_down_what_it_needs_of_it() {
    let calls: Vec<String> = notes(0..6, 20).into_iter().chain(["goal.write(All of them, six until now)".into()]).chain(notes(6..20, 20)).collect();
    let (_, sent) = run(&files(""), 8_192, "Go.", with(calls, "goal.write(All of them)"));
    for (before, after) in sent.iter().zip(&sent[1..]).filter(|(before, after)| !stand(after).is_empty() && section(before, "Goal") == section(after, "Goal")) {
        let leaves = stand(before).iter().any(|note| !stand(after).contains(note));
        let is_in_the_goal = section(before, "Goal").contains("six") && stand(before)[0] < 6;
        assert_eq!(section(before, "Now").contains("your oldest call leaves"), leaves && !is_in_the_goal, "{before}\n════{after}");
    }
    assert!(sent.iter().any(|prompt| section(prompt, "Now").contains("your oldest call leaves")));
}

#[test]
fn a_long_result_stands_open_and_its_line_says_where_and_what_is_short_stands_in_the_line() {
    let (_, sent) = run(&files(""), 32_768, "Go.", with(vec!["say(20, note1x)".into(), "say(900, note2x)".into()], "goal.write(Both)"));
    let last = sent.last().unwrap();
    assert!(section(last, "Done so far").contains("say(20, note1x) → note1x note1x note1x"), "{last}");
    assert!(section(last, "Done so far").contains("say(900, note2x) → note2x ") && section(last, "Done so far").contains("…: result ") && results(last) == [2], "{last}");
}

#[test]
fn read_results_leave_first_the_oldest_before_the_others_and_the_one_not_read_yet_is_whole() {
    let (_, sent) = run(&files(""), 8_192, "Go.", with(notes(0..8, 1_800), "goal.write(All of them)"));
    let last = sent.last().unwrap();
    assert_eq!(stand(last), [3, 4, 5, 6, 7]);
    let open = results(last);
    assert!(open.len() > 1 && open.len() < 5 && open == (8 - open.len()..8).collect::<Vec<_>>(), "{open:?}");
    assert!(!last.contains("left out here"), "{last}");
    assert!(section(last, "Done so far").lines().next().unwrap().ends_with(", no longer here"), "{last}");
}

#[test]
fn a_result_is_closed_by_its_name_and_the_same_call_shows_only_what_it_gave_last() {
    let calls = vec!["say(900, note1x)".into(), "say(900, note1x)".into(), "say(900, note2x)".into(), "skills.close(result 6)".into()];
    let (_, sent) = run(&files(""), 32_768, "Go.", with(calls, "goal.write(Both)"));
    assert_eq!((results(&sent[3]).as_slice(), results(&sent[4]).as_slice(), results(&sent[5]).as_slice()), (&[1][..], &[1, 2][..], &[2][..]), "{}", sent[5]);
}

#[test]
fn a_huge_result_is_cut_to_what_there_is_and_can_be_read_on() {
    let calls = notes(0..8, 100).into_iter().chain(["say(90000, huge)".into(), "history.read(20, 2)".into()]).collect();
    let (_, sent) = run(&files(""), 8_192, "Go.", with(calls, "goal.write(All of them)"));
    let after = &sent[sent.len() - 2];
    assert!(after.contains("## result 20: say(90000, huge)\nhuge") && after.contains("characters left out here; history.read(20) has them"), "{after}");
    assert_eq!(stand(after), [4, 5, 6, 7]);
    let read = section(sent.last().unwrap(), "Open").rsplit("## result ").next().unwrap().to_string();
    assert!(read.contains("history.read(20, 2)\npart 2 of ") && !read.contains("left out here"), "{read}");
}

/// The skill used longest ago goes first, then the files; what this answer needs stays.
#[test]
fn where_there_is_no_room_what_was_used_longest_ago_is_closed_and_the_model_is_told_so() {
    let calls = vec!["skills.open(small)".into(), "desk.open(3000)".into(), "desk.open(3000)".into(), "desk.read(file 0)".into(), "desk.open(3600)".into(), "desk.open(3600)".into(), "say(20, note1x)".into()];
    let (engine, sent) = run(&files(""), 8_192, "Go.", with(calls, "goal.write(It)"));
    assert!(told(&engine, "skills.close(").starts_with("skills.close(small, file 1) → closed small, file 1; the engine did, to make room"), "{}", told(&engine, "skills.close("));
    let after = &sent[6];
    assert!(section(after, "Now").contains("small, file 1 left # Open") && after.contains("### file 0") && !after.contains("### file 1"), "{after}");
    assert!(!section(&sent[8], "Now").contains("left # Open"), "it is told once");
    // What was closed is closed in the next request too.
    assert!(engine.history.messages.iter().filter(|message| message.words.contains("to make room")).count() >= 2);
}

#[test]
fn what_would_not_fit_even_then_is_refused_and_nothing_is_closed_for_it() {
    let (engine, sent) = run(&files(""), 8_192, "Go.", with(vec!["skills.open(small)".into(), "desk.open(40000)".into()], "goal.write(It)"));
    let refused = told(&engine, "desk.open(40000)");
    assert!(refused.contains("→ error: there is no room for ") && refused.contains(" are free. What could make room: small frees "), "{refused}");
    assert!(sent.last().unwrap().contains("## small\n"));
}

#[test]
fn a_skill_that_is_not_open_has_its_price_beside_its_name_and_the_room_is_told_from_the_half_on() {
    let (_, sent) = run(&files(""), 8_192, "Go.", with(vec!["skills.open(small)".into(), "desk.open(5000)".into(), "say(4000, note1x)".into()], "goal.write(It)"));
    assert!(section(&sent[0], "Skills").contains("\nlarge (2260): How it is done."), "{}", sent[0]);
    assert!(!section(&sent[2], "Skills").contains("small ("), "an open one is not listed");
    assert!(!sent[2].contains("tokens it may have"), "{}", sent[2]);
    let now = section(sent.last().unwrap(), "Now");
    assert!(now.contains(" of the 5980 tokens it may have. skills.close frees: file 0 (") && now.contains("small ("), "{now}");
}

#[test]
fn a_model_that_writes_no_goal_is_asked_for_one_and_then_what_left_is_summed_up() {
    let files = files("");
    let mut n = 0;
    let (mut engine, model) = engine(&files, 8_192, move |prompt| {
        if prompt.starts_with("Below are the older messages") {
            return "Notes were said.".into();
        }
        n += 1;
        if n < 30 { format!("think [go]\nact [say(400, note{n}x)]") } else { "think [ok]\nact [reply(Done.)]".into() }
    });
    pollster::block_on(engine.run("Go.")).unwrap();
    let sent = model.sent.lock().unwrap();
    let asked = sent.iter().position(|prompt| section(prompt, "Now").contains("there is no goal that keeps")).unwrap();
    let summed = sent.iter().position(|prompt| section(prompt, "Said before").contains("In place of the first ")).unwrap();
    assert!(asked < summed, "asked for it at {asked}, and summed up at {summed}");
    let last = sent.last().unwrap();
    assert!(last.contains("Notes were said.") && stand(last).last() == Some(&29) && stand(last).len() >= 5, "{last}");
}

// ── Tools that come with a skill ───────────────────────────────────────

fn by_skill() -> Arc<dyn Files> {
    let files = files("");
    files.write("agents/helper/agent.md", BY_SKILL).unwrap();
    files
}

#[test]
fn the_first_prompt_has_only_the_goal_the_skills_and_the_reply_and_a_skill_brings_its_tools() {
    let (_, sent) = run(&by_skill(), 32_768, "Go.", with(vec!["skills.close(talking)".into()], "goal.write(It), skills.open(talking, filing)"));
    let calls = |prompt: &str| section(prompt, "Tools").lines().map(|line| line.split('(').next().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(calls(&sent[0]), ["goal.write", "skills.open", "reply"]);
    assert_eq!(calls(&sent[1]), ["goal.write", "skills.open", "skills.close", "reply"], "what closes is there once something is open");
    assert!(section(&sent[1], "Open").starts_with("## talking\nTools:\nsay(long, word): Says a word often.\n\n## filing\nOpen one at a time.\nTools:\ndesk.open(long): Of a file.\ndesk.read(name): Of a file."), "{}", sent[1]);
    assert!(!sent[1].contains("desk.grow"), "without takes it away, whatever brings it");
    assert!(section(&sent[1], "How you answer").ends_with("An example, from another task:\nthink [I open it.]\nact [desk.open(80)]"), "{}", sent[1]);
    assert!(!section(&sent[2], "Open").contains("say(long") && section(&sent[2], "Skills").contains("talking ("), "{}", sent[2]);
}

#[test]
fn a_tool_that_two_open_skills_bring_is_told_once() {
    let (_, sent) = run(&by_skill(), 32_768, "Go.", with(vec!["skills.close(talking)".into()], "skills.open(talking, everything)"));
    assert_eq!(sent[1].matches("say(long, word)").count(), 1);
    assert_eq!(sent[2].matches("say(long, word)").count(), 1, "it stands under the other now");
}

#[test]
fn a_call_to_a_tool_that_is_not_open_opens_the_skill_that_takes_least_and_is_made() {
    let (engine, sent) = run(&by_skill(), 32_768, "Go.", with(vec!["say(20, note1x)".into()], "goal.write(It)"));
    assert!(told(&engine, "skills.open(").starts_with("skills.open(talking) → opened talking; say needs it"));
    assert!(told(&engine, "say(").contains("→ note1x"));
    assert!(sent[2].contains("## talking\n") && stand(&sent[2]) == [1], "{}", sent[2]);
}

/// Muse opened `theme.list` five times over, and was told each time that it was opened.
#[test]
fn one_that_is_open_is_not_said_to_be_opened_again() {
    let (engine, sent) = run(&by_skill(), 32_768, "Go.", with(vec!["skills.open(talking)".into(), "skills.open(desk.open)".into(), "skills.open(talking, small)".into()], "skills.open(talking, filing)"));
    let said: Vec<&str> = engine.history.messages.iter().filter(|message| message.words.starts_with("skills.open(")).map(|message| message.words.split_once(" → ").unwrap().1).collect();
    assert_eq!(said, ["opened talking, filing", "talking is open already: its text and its tools stand in # Open. Call one of them", "desk.open is no skill but a tool, and it is open: call it, as # Open says", "opened small"]);
    assert!(section(sent.last().unwrap(), "Open").contains("## talking\n"), "it stays open");
}

/// It had no line, since what is open stands under # Open: the prompt stayed the same, and so did the answer,
/// 139 times over.
#[test]
fn a_call_that_only_sees_to_the_prompt_and_moved_nothing_is_told_in_the_next_one() {
    let again = || "skills.open(talking)".to_string();
    let (_, sent) = run(&by_skill(), 32_768, "Go.", with(vec![again(), again(), again(), "say(20, note1x)".into()], "goal.write(It), skills.open(talking)"));
    let now = |at: usize| section(&sent[at], "Now");
    assert!(!now(1).contains("open already"), "{}", now(1));
    assert!(now(2).contains("skills.open(talking) → talking is open already: its text and its tools stand in # Open. Call one of them"), "{}", now(2));
    assert!(now(4).contains("The same call gave this same result 3 times") && now(4).contains("try something else"), "{}", now(4));
    assert!(!sent[5].contains("open already"), "only while it is so: {}", sent[5]);
}

/// `desk.look` is no tool: how those of `desk` are called stands in the next prompt.
#[test]
fn a_call_that_is_none_opens_the_skill_of_those_that_may_have_been_meant() {
    let (engine, sent) = run(&by_skill(), 32_768, "Go.", with(vec!["desk.look(a)".into()], "goal.write(It)"));
    assert!(told(&engine, "desk.look(").contains("→ error: no tool named desk.look. There is: desk.open(long)"));
    assert!(section(&sent[2], "Open").contains("desk.open(long): Of a file."), "{}", sent[2]);
}

#[test]
fn such_a_call_with_a_value_missing_or_wrong_is_not_made_and_says_which() {
    for (call, why) in [("say(20)", "word is left out"), ("say(often, a)", "long is to be a number, not \"often\"")] {
        let (engine, sent) = run(&by_skill(), 32_768, "Go.", with(vec![call.into()], "goal.write(It)"));
        assert!(told(&engine, "say(").contains(&format!("→ error: nothing was done: {why}")), "{}", told(&engine, "say("));
        assert!(sent[2].contains("## talking\n") && section(&sent[2], "Done so far").contains(why), "{}", sent[2]);
    }
}

#[test]
fn where_the_skill_of_such_a_call_does_not_fit_room_is_made_first() {
    let files = by_skill();
    let filing = format!("---\ndescription: Open files.\ntools: desk\n---\n{}\n", "Do it well. ".repeat(650));
    files.write("skills/filing.md", &filing).unwrap();
    files.write("skills/everything.md", &filing).unwrap();
    let (engine, _) = run(&files, 8_192, "Go.", with(vec!["desk.open(800)".into()], "goal.write(It), skills.open(large)"));
    assert!(told(&engine, "skills.close(").contains("closed large; the engine did, to make room"));
    assert!(told(&engine, "desk.open(").contains("→ opened 0"), "{}", told(&engine, "desk.open("));
}

#[test]
fn a_tool_that_no_skill_of_the_agents_brings_is_no_tool() {
    let (engine, _) = run(&by_skill(), 32_768, "Go.", with(vec!["desk.grow(20)".into()], "goal.write(It)"));
    assert!(told(&engine, "desk.grow").contains("→ error: no tool named desk.grow"));
    // One whose tools a person listed gets none by a skill.
    let files = files("");
    files.write("agents/helper/agent.md", "---\ntools: say\nskills: filing\n---\nYou help.\n").unwrap();
    let (engine, sent) = run(&files, 32_768, "Go.", with(vec!["desk.open(80)".into()], "skills.open(filing)"));
    assert!(told(&engine, "desk.open").contains("→ error: no tool named desk.open"));
    assert!(section(&sent[1], "Open").contains("## filing\nOpen one at a time.") && !sent[1].contains("desk.open(long)"), "{}", sent[1]);
}

#[test]
fn a_file_that_is_open_is_shown_also_while_its_skill_is_closed() {
    let (_, sent) = run(&by_skill(), 32_768, "Go.", with(vec!["skills.close(filing)".into()], "desk.open(800)"));
    assert!(sent[2].contains("### file 0") && !sent[2].contains("desk.open(long)"), "{}", sent[2]);
}

#[test]
fn a_tool_or_group_named_in_place_of_a_skill_opens_the_one_that_brings_it() {
    let (engine, _) = run(&by_skill(), 32_768, "Go.", with(Vec::new(), "skills.open(desk, nothing)"));
    assert_eq!(engine.history.messages.iter().find(|message| message.words.starts_with("skills.open(")).map(|message| message.words.split("; ").next().unwrap()), Some("skills.open(desk, nothing) → opened filing"));
}

// ── What always holds ──────────────────────────────────────────────────

/// A long history from before, whose letters are more tokens than those of the prompt they were guessed from.
#[test]
fn what_is_asked_for_a_summary_is_no_longer_than_a_prompt_may_be() {
    let files = files("");
    let numbers = (0..60).map(|n| format!("say(780, {n};3,1)"));
    run(&files, 1_048_576, "Go.", std::iter::once("skills.open(large)".to_string()).chain(numbers).chain(["reply(Done.)".into()]).collect());
    let mut calls = vec!["reply(Done.)", "say(20, c)", "say(20, b)"];
    let (mut engine, model) = engine(&files, 16_384, move |prompt| if prompt.starts_with("Below are") { "Numbers were said.".into() } else { format!("think [ok]\nact [{}]", calls.pop().unwrap()) });
    pollster::block_on(engine.run("And now?")).unwrap();
    let sent = model.sent.lock().unwrap();
    let asked: Vec<usize> = sent.iter().filter(|prompt| prompt.starts_with("Below are")).map(|prompt| tokens(prompt)).collect();
    assert!(!asked.is_empty() && asked.iter().all(|long| *long <= 16_384 * 73 / 100), "{asked:?}");
}

#[test]
fn an_answer_that_was_cut_off_is_told_so_and_none_of_it_is_done() {
    let files = files("");
    let mut n = 0;
    let (mut engine, _) = engine(&files, 8_192, move |_| {
        n += 1;
        match n {
            1 => format!("think [go]\nact [say(10, a), say(10, {})]", "b ".repeat(3_000)),
            _ => "think [ok]\nact [reply(Done.)]".into(),
        }
    });
    pollster::block_on(engine.run("Go.")).unwrap();
    let told: Vec<&str> = engine.history.messages.iter().filter(|message| message.role != Role::Model).map(|message| message.words.as_str()).collect();
    assert!(told.len() == 2 && told[1].starts_with("Your answer was cut off at 1966 tokens, so nothing of it was done."), "{told:?}");
}

/// The one after it is heard, also where it stands beside a call again: no model is held there for ever.
#[test]
fn a_reply_beside_calls_waits_until_what_they_gave_is_read() {
    let beside = || vec!["say(20, one), reply(It said two.)".to_string(), "reply(It said one.)".into()];
    let (engine, sent) = run(&files(""), 32_768, "Go.", beside());
    assert!(section(&sent[1], "Now").contains("reply → error, so the person was shown nothing: Your reply stood beside say, "), "{}", sent[1]);
    assert!(engine.history.messages.iter().any(|message| message.words.contains("It said one.")));
    let calls = vec!["say(20, one), reply(It said two.)".to_string(), "say(20, one), reply(It said one.)".into()];
    assert_eq!(run(&files(""), 32_768, "Go.", calls).1.len(), 2);
    assert_eq!(run(&files("reply-alone: off\n"), 32_768, "Go.", beside()).1.len(), 1);
    // Its goal tells the model nothing that it did not know.
    assert_eq!(run(&files(""), 32_768, "Go.", vec!["goal.write(It), reply(Done.)".into()]).1.len(), 1);
}

#[test]
fn a_result_that_a_model_makes_up_is_left_out_and_the_call_is_made() {
    let made_up = "say(10, a) → written, one, two, say(5, b), \"say(5, c) → no\"";
    let (engine, _) = run(&files(""), 32_768, "Go.", vec![made_up.into(), "reply(Done.)".into()]);
    let told: Vec<&str> = engine.history.messages.iter().filter(|message| message.role != Role::Model).map(|message| message.words.as_str()).collect();
    assert_eq!(told[1..4], ["say(10, a) → a a a a a ", "say(5, b) → b b b ", "say(5, c) → c c c "], "{told:?}");
    assert!(told[4].starts_with("What you wrote after → was not from a tool"), "{told:?}");
}

#[test]
fn a_tool_that_an_artifact_has_not_is_told_with_those_that_it_has() {
    let (engine, _) = run(&files(""), 32_768, "Go.", vec!["desk.write(a), chair.open(b)".into(), "reply(Done.)".into()]);
    let told = |call: &str| engine.history.messages.iter().find(|message| message.role == Role::Tool && message.words.starts_with(call)).unwrap().words.clone();
    assert!(told("desk.write").ends_with("no tool named desk.write. There is: desk.open(long), desk.read(name), desk.grow(long)"), "{}", told("desk.write"));
    assert!(told("chair.open").contains("There is: skills.open(skill), desk.open(long)"), "{}", told("chair.open"));
}

#[test]
fn what_a_small_window_is_told_is_short_and_a_larger_one_is_told_all() {
    let files = files("instructions: bare, short from 16384, whole from 32768\ntools: bare, short from 16384, whole from 32768\n");
    files.write("agents/helper/agent.md", "---\ndescription: A helper.\ntools: say\n---\nYou help. Do it gladly.\nBe kind. Always.\n").unwrap();
    let told = [8_192, 16_384, 32_768].map(|window| {
        let (engine, _) = engine(&files, window, |_| String::new());
        let mut engine = engine;
        pollster::block_on(engine.prompt())
    });
    assert!(told[0].starts_with("# You\nA helper.\n") && told[0].contains("\nsay(long, word)\n"), "{}", told[0]);
    assert!(told[1].starts_with("# You\nYou help.\nBe kind.\n") && told[1].contains("\nsay(long, word): Says a word often.\n"), "{}", told[1]);
    assert!(told[2].starts_with("# You\nYou help. Do it gladly.\nBe kind. Always.\n"), "{}", told[2]);
    assert!(tokens(&told[0]) < tokens(&told[1]) && tokens(&told[1]) < tokens(&told[2]));
}

/// The next number of a row that is the same each time it is begun with the same one.
fn next(state: &mut u64, below: usize) -> usize {
    *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
    (*state >> 33) as usize % below
}

/// Whatever a model does, in any order: opens more than there is room for, asks for results longer than its
/// window, makes many calls in one answer, writes goals too long, answers what cannot be read; whatever
/// grows by itself; and however long the person speaks. `RUNS=200` for more of them.
#[test]
fn no_prompt_is_ever_longer_than_the_window_less_the_room_for_an_answer() {
    let mut longest = Vec::new();
    for window in [8_192, 16_384, 32_768, 65_536] {
        let mut most_sent = 0;
        for seed in 0..std::env::var("RUNS").map_or(4, |runs| runs.parse().unwrap()) {
            let files = if seed % 2 == 1 { by_skill() } else { files("") };
            for request in 0..3 {
                let (mut state, mut steps) = (seed * 97 + request * 13 + window as u64, 0);
                let mut said_with = state ^ 0xabc;
                let (mut engine, model) = engine(&files, window, move |prompt| {
                    if prompt.starts_with("Below are the older messages") {
                        return "So far it went well. ".repeat(next(&mut state, 60));
                    }
                    steps += 1;
                    if steps > 25 {
                        return "think [ok]\nact [reply(Done?)]".into();
                    }
                    let of = |state: &mut u64, most: usize| [next(state, 200), next(state, most / 8), next(state, most * 4)][next(state, 3)];
                    let call = |state: &mut u64| match next(state, 12) {
                        0 => "skills.open(small)".to_string(),
                        1 => "skills.open(large)".to_string(),
                        2 => "skills.close(large)".to_string(),
                        3 => format!("desk.open({})", of(state, window)),
                        4 => format!("desk.grow({})", next(state, window / 8)),
                        5 => format!("skills.close(file {})", next(state, 9)),
                        6 if next(state, 3) > 0 => format!("goal.write(<<<\n{}\n>>>)", "Reach 1.5, 2.5; ".repeat(next(state, window / 40))),
                        6 => "skills.open(talking, filing)".to_string(),
                        7 => format!("history.read({}, 2)", next(state, 40)),
                        _ => format!("say({}, {})", of(state, window), ["word", "7;3,1", "a.b(c)=1"][next(state, 3)]),
                    };
                    let many = if next(&mut state, 8) == 0 { 1 + next(&mut state, 25) } else { 1 };
                    match next(&mut state, 30) {
                        0 => "It cannot be read. ".repeat(next(&mut state, 400)),
                        _ => format!("think [go on]\nact [{}]", (0..many).map(|_| call(&mut state)).collect::<Vec<_>>().join(", ")),
                    }
                });
                engine.retries = 1_000;
                let long = [10, 300, window / 4, window * 2][next(&mut said_with, 4)];
                let said = "Make 3 of them, please; ".repeat(long / 24 + 1);
                let came = pollster::block_on(engine.run(&said));
                assert!(came.is_ok(), "{window}, {seed}: {came:?}");
                let most = window - window * 24 / 100;
                for prompt in model.sent.lock().unwrap().iter() {
                    let count = tokens(prompt);
                    assert!(count <= most.min(window * 73 / 100), "{window}, {seed}: a prompt of {count} tokens\n{prompt}");
                    most_sent = most_sent.max(count);
                }
            }
        }
        longest.push((window, most_sent));
    }
    // It is no proof where no prompt came near.
    assert!(longest.iter().all(|(window, sent)| sent * 100 > window * 70), "{longest:?}");
}

/// Beyond 64K no model was asked: only that what stands there follows from the same numbers.
#[test]
fn a_window_of_any_size_is_reckoned_the_same_way() {
    for window in [131_072, 262_144, 1_048_576] {
        let calls = notes(0..80, 6_000).into_iter().chain(["desk.open(120000)".into()]).collect();
        let (engine, sent) = run(&files(""), window, "Go.", with(calls, "goal.write(All of them), skills.open(large)"));
        let last = sent.last().unwrap();
        assert!(tokens(last) <= window * 73 / 100 && last.contains("## large\n") && last.contains("### file 0"));
        assert_eq!((engine.holds().actions, engine.holds().left), (0, 0), "the goal is reached");
        assert_eq!(stand(last).len(), 14, "{window}: the fifteenth opened the file");
        assert!(results(last).len() > 1 && !last.contains("left out here"), "{window}: {:?}", results(last));
    }
}
