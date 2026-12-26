//! The engine as one request runs it: skills opened and kept, a bad answer retried once then stopped,
//! a call written wrong told back, a call that only repeats itself, a long history shortened, an
//! engine's file read with file:line errors.

use std::sync::Arc;

use engine::tool::{Tool, at_once};
use engine::{EngineSpec, Files, Local, Markdown, Memory, ReactEngine, Role, Scripted, Stop, Toolbox, read};

const REACT: &str = include_str!("../../chat/shipped/responses/React.md");
const BRIEF: &str = "---\ndescription: Answers in as few words as will do.\n---\nAnswer in one short sentence. No greeting, no offer of more help.\nIf a number is the answer, give the number alone.\n";

/// A script here calls and replies in one answer: what is tried is what the calls do (`context.rs` has the rest).
const SHORT: &str = "---\nreply-alone: off\nactions: 15\n---\n";

fn files(engine: &str) -> Arc<dyn Files> {
    Arc::new(Memory::of([("responses/React.md", REACT), ("skills/brief.md", BRIEF), ("agents/helper/agent.md", engine), ("cycles/request.md", SHORT)]))
}

fn engine(files: &Arc<dyn Files>, answers: &[&str]) -> ReactEngine {
    let spec: EngineSpec = read(&Markdown::new(files.clone()), "helper").unwrap();
    let model = Arc::new(Scripted::new(answers.iter().copied()));
    let echo = Tool::new("echo", "Says it again.", &["words"], at_once(|words| Ok(words.to_string())));
    ReactEngine::new(spec, model, Arc::new(Markdown::new(files.clone())), &Toolbox::of([echo.into()])).unwrap()
}

const WITH_SKILLS: &str = "---\nskills: brief\n---\nHelp.\n";

#[test]
fn a_skill_opened_is_in_the_prompt_and_still_open_in_the_next_request() {
    let files = files(WITH_SKILLS);
    let mut first = engine(&files, &["think [short]\nact [skills.open(brief), reply(ok)]"]);
    assert!(first.write().contains("\nbrief (40): Answers in as few words as will do."));
    assert_eq!(pollster::block_on(first.run("hi")).unwrap(), "ok");
    let second = engine(&files, &[]);
    assert_eq!(second.skills.opened(), ["brief"]);
    assert!(second.write().contains("# Open\n## brief\nAnswer in one short sentence."));
}

#[test]
fn a_skill_closed_leaves_the_prompt() {
    let files = files(WITH_SKILLS);
    pollster::block_on(engine(&files, &["think [a]\nact [skills.open(brief), reply(ok)]"]).run("hi")).unwrap();
    pollster::block_on(engine(&files, &["think [b]\nact [skills.close(brief), reply(ok)]"]).run("again")).unwrap();
    let third = engine(&files, &[]);
    assert!(third.skills.opened().is_empty());
    assert!(!third.write().contains("## brief"));
}

#[test]
fn an_answer_that_cannot_be_read_is_asked_again_once_then_the_engine_stops() {
    let files = files("---\n---\nHelp.\n");
    let mut retried = engine(&files, &["nonsense", "think [ok]\nact [reply(fine)]"]);
    assert_eq!(pollster::block_on(retried.run("hi")).unwrap(), "fine");
    let mut stopped = engine(&files, &["nonsense", "still nonsense"]);
    let error = pollster::block_on(stopped.run("hi")).unwrap_err();
    assert!(matches!(&error, engine::Error::Unread(why) if why.starts_with("no answer could be read, 2 times running")), "{error}");
    assert!(files.read("agents/helper/history.jsonl").unwrap().unwrap().contains("could not be read"));
}

#[test]
fn a_call_not_written_name_input_is_told_back() {
    let files = files("---\n---\nHelp.\n");
    let mut engine = engine(&files, &["think [x]\nact [reply]", "think [y]\nact [reply(done)]"]);
    assert_eq!(pollster::block_on(engine.run("hi")).unwrap(), "done");
    assert!(files.read("agents/helper/history.jsonl").unwrap().unwrap().contains("reply → error: a call is written name(input)"));
}

#[test]
fn an_answer_with_no_call_is_told_so_and_the_loop_goes_on() {
    let files = files("---\n---\nHelp.\n");
    assert_eq!(pollster::block_on(engine(&files, &["think [x]\nact []", "think [y]\nact [reply(done)]"]).run("hi")).unwrap(), "done");
    assert!(files.read("agents/helper/history.jsonl").unwrap().unwrap().contains("You called no tool"));
}

/// What only turns text into other text answers so, for ever: here the answer itself is the same each time.
#[test]
fn one_empty_answer_again_and_again_ends_the_request_and_others_do_not() {
    let empty = "think []\nact []";
    let files = files("---\ntools: echo\n---\nHelp.\n");
    let error = pollster::block_on(engine(&files, &[empty; 50]).run("hi")).unwrap_err();
    assert!(matches!(&error, engine::Error::Unread(why) if why.contains("3 times running")), "{error}");
    let (thinks, acts) = ("think [I look first]\nact []", "think [x]\nact [echo(a)]");
    let goes_on = [empty, empty, thinks, empty, empty, acts, empty, empty, "think [y]\nact [reply(done)]"];
    assert_eq!(pollster::block_on(engine(&files, &goes_on).run("hi")).unwrap(), "done");
}

#[test]
fn a_tool_called_inside_its_artifact_or_itself_is_the_one_that_was_meant() {
    let files = files("---\nskills: brief\ntools: echo\n---\nHelp.\n");
    let mut engine = engine(&files, &["think [x]\nact [skills(open(brief)), skills(skills.close(brief)), skills(open: brief), skills(close=brief), echo(echo(a)), echo(sum(b)), skills(shut(brief)), reply(ok)]"]);
    pollster::block_on(engine.run("hi")).unwrap();
    let told: Vec<&str> = engine.history.messages.iter().filter(|message| message.role == Role::Tool).map(|message| message.words.as_str()).collect();
    assert_eq!(told, ["skills.open(brief) → opened brief", "skills.close(brief) → closed brief", "skills.open(brief) → opened brief", "skills.close(brief) → closed brief", "echo(a) → a", "echo(sum(b)) → sum(b)", "skills(shut(brief)) → error: no tool named skills. There is: skills.open(skill), skills.close(skill)"]);
}

#[test]
fn the_same_call_with_the_same_result_is_told_so_at_the_third_time() {
    let files = files("---\ntools: echo\n---\nHelp.\n");
    let answers = ["think [a]\nact [echo(a)]", "think [a]\nact [echo(a)]", "think [a]\nact [echo(a)]", "think [b]\nact [echo(b), reply(ok)]"];
    let mut engine = engine(&files, &answers);
    pollster::block_on(engine.run("hi")).unwrap();
    let told: Vec<bool> = engine.history.messages.iter().filter(|message| message.role == Role::Tool).map(|message| message.words.contains("3 times, and nothing new")).collect();
    assert_eq!(told, [false, false, true, false]);
}

/// Two calls in turn that give nothing new are a loop too; one that comes again after something new is none.
#[test]
fn calls_that_only_take_turns_are_told_so_and_what_comes_again_after_something_new_is_not() {
    let answers = |calls: [&str; 7]| calls.map(|call| format!("think [a]\nact [echo({call})]")).into_iter().chain(["think [b]\nact [reply(ok)]".to_string()]).collect::<Vec<_>>();
    for (calls, told) in [(["a", "b", "a", "b", "a", "b", "a"], [false, false, false, false, false, true, true]), (["a", "b", "a", "c", "a", "d", "a"], [false; 7])] {
        let files = files("---\ntools: echo\n---\nHelp.\n");
        let answers = answers(calls);
        let mut engine = engine(&files, &answers.iter().map(String::as_str).collect::<Vec<_>>());
        pollster::block_on(engine.run("hi")).unwrap();
        let came: Vec<bool> = engine.history.messages.iter().filter(|message| message.role == Role::Tool).map(|message| message.words.contains("nothing new came in between")).collect();
        assert_eq!(came, told);
    }
}

/// Whoever watches from outside speaks in the chat before a prompt, and ends the request with an error.
#[test]
fn what_is_said_before_a_prompt_is_in_it_and_an_error_there_ends_the_request() {
    let files = files("---\ntools: echo\n---\nHelp.\n");
    let mut engine = engine(&files, &["think [a]\nact [echo(a)]", "think [a]\nact [echo(b)]"]);
    let (store, asked) = (engine.history.store.clone(), std::rc::Rc::new(std::cell::Cell::new(0)));
    let prompts = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (seen, counts) = (prompts.clone(), asked.clone());
    engine = engine.watching(move |what, text| if what == "prompt" { seen.borrow_mut().push(text.to_string()) });
    engine.before = Some(Box::new(move || {
        counts.set(counts.get() + 1);
        let said = match counts.get() {
            2 => store.append("helper", &[engine::Message::now(Role::Engine, "Look at b.")]),
            3 => Err(engine::Error::Stopped("enough".into())),
            _ => Ok(()),
        };
        Box::pin(async move { said })
    }));
    assert_eq!(pollster::block_on(engine.run("hi")), Err(engine::Error::Stopped("enough".into())));
    let prompts = prompts.borrow();
    assert_eq!((prompts.len(), prompts[0].contains("Look at b."), prompts[1].contains("Look at b.")), (2, false, true));
}

#[test]
fn a_long_call_is_told_in_short_among_the_calls_and_kept_whole_in_the_file() {
    let files = files("---\ntools: echo\n---\nHelp.\n");
    let long = format!("echo(begins {} ends)", "x".repeat(2_000));
    let mut engine = engine(&files, &[&format!("think [a]\nact [{long}, reply(ok)]")]);
    pollster::block_on(engine.run("hi")).unwrap();
    let shown = engine.write();
    assert!(!shown.contains(&long) && shown.contains(" echo(begins xx") && shown.contains("## result "), "{shown}");
    assert!(files.read("agents/helper/history.jsonl").unwrap().unwrap().contains(&long));
}

/// Several wait at once, each woken for itself: whoever only wakes the last would leave the others waiting.
#[test]
fn a_stop_wakes_all_who_wait() {
    struct Wakes(std::sync::atomic::AtomicUsize);
    impl std::task::Wake for Wakes {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let (stop, woken) = (Stop::default(), [(); 3].map(|()| Arc::new(Wakes(Default::default()))));
    let mut waits: Vec<_> = woken.iter().map(|_| Box::pin(stop.or_stopped(Box::pin(std::future::pending::<()>())))).collect();
    for _ in 0..2 {
        for (one, wakes) in waits.iter_mut().zip(&woken) {
            assert!(one.as_mut().poll(&mut std::task::Context::from_waker(&wakes.clone().into())).is_pending());
        }
    }
    stop.now();
    assert_eq!(woken.each_ref().map(|wakes| wakes.0.load(std::sync::atomic::Ordering::Relaxed)), [1, 1, 1]);
}

/// A server that takes the question and never answers, asked as the app asks its model.
#[test]
fn a_stop_does_not_wait_for_a_model_that_never_answers() {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    let stop = Stop::default();
    let person = stop.clone();
    std::thread::spawn(move || {
        // The first to come is the prompt's count: hung up on. The next is the question itself.
        drop(server.accept().unwrap());
        let _held = server.accept().unwrap();
        person.now();
        std::thread::sleep(std::time::Duration::from_secs(20));
    });
    let files = files("---\n---\nHelp.\n");
    let mut engine = engine(&files, &[]);
    engine.inference = Arc::new(Local { base, ..Local::default() });
    engine.stop = stop;
    let began = std::time::Instant::now();
    assert_eq!(pollster::block_on(engine.run("hi")).unwrap_err().to_string(), "you stopped it");
    assert!(began.elapsed() < std::time::Duration::from_secs(5), "{:?}", began.elapsed());
}

#[test]
fn a_field_the_engine_does_not_know_is_refused_at_its_line() {
    let files = files("---\ndescription: x\ncolour: red\n---\nHelp.\n");
    let error = read::<EngineSpec>(&Markdown::new(files.clone()), "helper").unwrap_err().to_string();
    assert!(error.contains("agents/helper/agent.md:3") && error.contains("colour"), "{error}");
}

const DESK: &str = "---\ndescription: Where words are said again.\ntools: echo\nskills: brief\nalways: kind\n---\nEcho is patient.\nAsk it twice.\n";
const KIND: &str = "---\ndescription: Be kind.\n---\nSay please.\n";

#[test]
fn an_artifact_from_a_file_brings_its_tools_skills_and_text_each_to_its_own_section() {
    let files = files("---\nartifacts: desk\n---\nHelp.\n");
    files.write("artifacts/desk.md", DESK).unwrap();
    files.write("skills/kind.md", KIND).unwrap();
    let mut engine = engine(&files, &["think [x]\nact [echo(a), skills.open(brief), skills.close(kind), reply(ok)]"]);
    let prompt = engine.write();
    assert!(prompt.contains("\necho(words): Says it again."), "{prompt}");
    assert!(prompt.contains("\nbrief (40): ") && prompt.contains("# Open\n## kind\nSay please."), "{prompt}");
    assert!(prompt.contains("\n## desk\nEcho is patient.\nAsk it twice."), "{prompt}");
    let titles: Vec<usize> = ["# You", "# Tools", "# Skills", "# Open", "# How you answer", "# Now"].iter().map(|title| if *title == "# You" { 0 } else { prompt.find(&format!("
{title}
")).unwrap() }).collect();
    assert!(titles.is_sorted(), "the sections keep their order");
    pollster::block_on(engine.run("hi")).unwrap();
    let told: Vec<&str> = engine.history.messages.iter().filter(|message| message.role == Role::Tool).map(|message| message.words.as_str()).collect();
    assert_eq!(told, ["echo(a) → a", "skills.open(brief) → opened brief", "skills.close(kind) → error: kind is always open: it stands in # Open"]);
}

#[test]
fn what_an_agent_or_an_artifact_names_and_is_not_there_is_an_error_at_its_line() {
    let files = files("---\ndescription: x\nalways: gone\n---\nHelp.\n");
    let said = |files: &Arc<dyn Files>| read::<EngineSpec>(&Markdown::new(files.clone()), "helper").unwrap_err().to_string();
    assert_eq!(said(&files), "agents/helper/agent.md:3: always: skills gone: there is none by that name");
    files.write("agents/helper/agent.md", "---\nartifacts: desk\n---\nHelp.\n").unwrap();
    files.write("artifacts/desk.md", "---\ndescription: x\nskills: gone\n---\n").unwrap();
    assert!(said(&files).contains("artifacts/desk.md:3: skills: "), "{}", said(&files));
    files.write("artifacts/desk.md", "---\ndescription: x\ntools: gone\n---\n").unwrap();
    let spec: EngineSpec = read(&Markdown::new(files.clone()), "helper").unwrap();
    let refused = ReactEngine::new(spec, Arc::new(Scripted::new([""; 0])), Arc::new(Markdown::new(files.clone())), &Toolbox::default()).err().unwrap();
    assert_eq!(refused.to_string(), "artifacts/desk.md: tools: no tool named gone");
}

/// An engine in the middle of a long talk: its model reads `window` words, and it has no tools, so it is
/// never asked for a goal.
fn long_talk(files: &Arc<dyn Files>, answers: &[&str], window: usize) -> ReactEngine {
    let mut engine = engine(files, &[]);
    for n in 0..10 {
        engine.history.add(Role::Person, format!("Part {n} {}", "so ".repeat(60))).unwrap();
        engine.history.add(Role::Model, format!("think [step {n}]\nact [reply(part {n} it is)]")).unwrap();
    }
    engine.inference = Arc::new(Scripted { window: Some(window), ..Scripted::new(answers.iter().copied()) });
    engine
}

const TALKS: &str = "---\n---\nHelp.\n";

/// How many words the prompt has with nothing said yet: a window is chosen from it.
fn empty_prompt(files: &Arc<dyn Files>) -> usize {
    engine(files, &[]).write().split_whitespace().count()
}

#[test]
fn what_no_longer_fits_is_summed_up_and_the_store_keeps_it_all() {
    let files = files(TALKS);
    let window = empty_prompt(&files) + 700;
    let mut engine = long_talk(&files, &["The person wants a boat.", "think [go]\nact [reply(It floats.)]"], window);
    let request = "Paint the boat red, and only red.";
    assert_eq!(pollster::block_on(engine.run(request)).unwrap(), "It floats.");
    let prompt = engine.write();
    assert!(prompt.contains("# Said before\nIn place of the first ") && prompt.contains("The person wants a boat."), "{prompt}");
    assert!(prompt.contains("person: Part 9") && !prompt.contains("person: Part 0"), "{prompt}");
    assert!(prompt.contains(&format!("# Asked\n{request}")), "{prompt}");
    let kept = files.read("agents/helper/history.jsonl").unwrap().unwrap();
    assert!(kept.contains("Part 0") && kept.contains("\"role\":\"summary\""), "{kept}");
    // The next request's engine reads the same summary back.
    assert!(self::engine(&files, &[]).write().contains("# Said before\nIn place of the first "));
}

#[test]
fn a_summary_that_does_not_come_loses_nothing_and_the_work_goes_on() {
    for summary in ["", &"far too long ".repeat(2_000)] {
        let files = files(TALKS);
        let mut engine = long_talk(&files, &[summary, "think [go]\nact [reply(It floats.)]"], empty_prompt(&files) + 700);
        assert_eq!(pollster::block_on(engine.run("Go on.")).unwrap(), "It floats.");
        assert!(engine.write().contains("person: Part 9") && !engine.write().contains("In place of the first"));
        assert!(files.read("agents/helper/history.jsonl").unwrap().unwrap().contains("Part 0"));
    }
}

/// What the engine told while it ran: (what, text).
fn told_by(engine: ReactEngine, said: &str) -> (ReactEngine, Vec<(String, String)>) {
    let seen: Arc<std::sync::Mutex<Vec<(String, String)>>> = Arc::default();
    let shown = seen.clone();
    let mut engine = engine.watching(move |what, text| shown.lock().unwrap().push((what.to_string(), text.to_string())));
    pollster::block_on(engine.run(said)).unwrap();
    let seen = seen.lock().unwrap().clone();
    (engine, seen)
}

#[test]
fn a_talk_longer_than_the_model_can_read_is_summed_up_in_rounds_it_can_read() {
    let files = files(TALKS);
    let window = empty_prompt(&files) + 1500;
    let mut engine = long_talk(&files, &[], window);
    for n in 0..60 {
        engine.history.add(Role::Person, format!("more {n} {}", "so ".repeat(60))).unwrap();
    }
    engine.inference = Arc::new(Scripted { window: Some(window), ..Scripted::new(std::iter::repeat_n("So far.", 40)) });
    let asked: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let shown = asked.clone();
    let mut engine = engine.watching(move |what, text| if what == "summing up" { shown.lock().unwrap().push(text.to_string()) });
    // The script never replies: the summing up is what is looked at.
    pollster::block_on(engine.run("Go on.")).unwrap_err();
    let asked = asked.lock().unwrap().clone();
    assert!(asked.len() > 1 && asked.iter().all(|question| question.split_whitespace().count() < window), "{} rounds", asked.len());
    assert!(!engine.now.length.clone().unwrap().is_nearly_full(80));
}

#[test]
fn a_summary_that_did_not_come_is_not_asked_for_again_at_every_step() {
    let files = files(TALKS);
    let step = "think [go]\nact []";
    let engine = long_talk(&files, &["", step, step, "think [go]\nact [reply(It floats.)]"], empty_prompt(&files) + 700);
    let (_, told) = told_by(engine, "Go on.");
    assert_eq!(told.iter().filter(|(what, _)| what == "summing up").count(), 1);
}

#[test]
fn a_prompt_full_of_what_is_open_says_what_to_close_and_asks_for_no_summary() {
    let files = files(WITH_SKILLS);
    files.write("skills/brief.md", &format!("---\ndescription: x\n---\n{}\n", "Short. ".repeat(300))).unwrap();
    let window = (empty_prompt(&files) + 460) * 100 / 73;
    let mut engine = engine(&files, &[]);
    engine.skills.opens("brief").unwrap();
    engine.inference = Arc::new(Scripted { window: Some(window), ..Scripted::new(["think [x]\nact [skills.close(brief), reply(ok)]"]) });
    let (_, told) = told_by(engine, "hi");
    let prompt = &told.iter().find(|(what, _)| what == "prompt").unwrap().1;
    assert!(prompt.contains("skills.close frees: brief (") && prompt.contains("nearly as long as you can read"), "{prompt}");
    assert!(told.iter().all(|(what, _)| what != "summing up"));
}

#[test]
fn a_step_that_changes_nothing_but_the_history_leaves_the_prompt_before_it_as_it_was() {
    let files = files("---\ntools: echo\n---\nHelp.\n");
    let engine = engine(&files, &["think [x]\nact [echo(a)]", "think [y]\nact [echo(b)]", "think [z]\nact [reply(ok)]"]);
    let seen: Arc<std::sync::Mutex<Vec<String>>> = Arc::default();
    let shown = seen.clone();
    let mut engine = engine.watching(move |what, text| if what == "prompt" { shown.lock().unwrap().push(text.to_string()) });
    pollster::block_on(engine.run("hi")).unwrap();
    let prompts = seen.lock().unwrap().clone();
    let (before, _) = prompts[1].split_once("\n\n# Now").unwrap();
    assert!(before.contains(" echo(a) → a") && prompts[2].starts_with(before), "{before}\n----\n{}", prompts[2]);
}

#[test]
fn a_prompt_no_tokenizer_counts_is_measured_by_its_characters() {
    let files = files("---\n---\nHelp.\n");
    let mut engine = engine(&files, &[]);
    // Port 9 answers nobody.
    engine.inference = Arc::new(Local { base: "http://127.0.0.1:9".into(), ..Local::default() });
    let prompt = pollster::block_on(engine.prompt());
    // (Nobody told how much it holds: 32,768 tokens, and 73 percent of them are the prompt's.)
    let length = engine.now.length.clone().unwrap();
    assert!(!length.is_counted && length.tokens >= prompt.len() / 4 && engine.now.most == Some(23_920), "{length:?}");
}

#[test]
fn a_call_written_inside_itself_is_that_call_even_with_a_bracket_too_few() {
    let files = files("---\ntools: echo\n---\nHelp.\n");
    let mut engine = engine(&files, &["think [x]\nact [\"echo(echo(a, b)\", echo(echo(c)), reply(ok)]"]);
    pollster::block_on(engine.run("hi")).unwrap();
    let told: Vec<&str> = engine.history.messages.iter().filter(|message| message.role == Role::Tool).map(|message| message.words.as_str()).collect();
    assert_eq!(told, ["echo(a, b) → a, b", "echo(c) → c"]);
}

#[test]
fn several_calls_written_inside_an_artifacts_name_are_each_made() {
    let files = files("---\nskills: brief, kind\n---\nHelp.\n");
    files.write("skills/kind.md", KIND).unwrap();
    let mut engine = engine(&files, &["think [x]\nact [skills(open(brief)\nopen(name: kind)\nclose(brief)), skills(close, brief), skills.open((name: kind)), skills({\"open\": \"brief\"}), skills.close(kind); skills.open(kind); skills.close(kind);, skills.open(a); b(c), reply(ok)]"]);
    pollster::block_on(engine.run("hi")).unwrap();
    let told: Vec<&str> = engine.history.messages.iter().filter(|message| message.role == Role::Tool).map(|message| message.words.as_str()).collect();
    assert_eq!(told, ["skills.open(brief) → opened brief", "skills.open(name: kind) → opened kind", "skills.close(brief) → closed brief", "skills.close(brief) → brief is not open", "skills.open(name: kind) → kind is open already: its text and its tools stand in # Open. Call one of them", "skills.open(brief) → opened brief", "skills.close(kind) → closed kind", "skills.open(kind) → opened kind", "skills.close(kind) → closed kind", "skills.open(a); b(c) → error: no skill named a); b(c (there are: brief, kind)"]);
}
/// Work went in phases once. A file from then opens; one that is to wait for the person after a phase does not start,
/// for nothing would hold it there now.
#[test]
fn a_file_with_phases_opens_and_one_that_waited_after_a_phase_does_not_go_on_without_the_persons_word() {
    let store = |ask: &str| -> Arc<dyn engine::Store> { Arc::new(Markdown::new(Arc::new(Memory::of([("responses/React.md", include_str!("../../chat/shipped/responses/React.md")), ("agents/ada/agent.md", &format!("---\nphases: design, build\n{ask}---\nHi.\n"))])))) };
    let begins = |ask: &str| {
        let store = store(ask);
        let spec: EngineSpec = read(store.as_ref(), "ada").unwrap();
        ReactEngine::new(spec, Arc::new(Scripted::new([""; 0])), store, &Toolbox::default()).map(|_| ())
    };
    assert_eq!(begins(""), Ok(()));
    assert!(begins("ask: design\n").unwrap_err().to_string().contains("it would not wait for your word there"));
}
