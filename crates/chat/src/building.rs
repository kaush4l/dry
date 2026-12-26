//! building.rs: tests of an agent that builds in its folder: files and terminal, what goes on by
//! itself, phases, memory, stopping. A stand-in does the work on this Mac (`stand_in.rs`).

use std::sync::{Arc, Mutex};

use engine::{Scripted, Store, Toolbox};

use crate::stand_in::StandIn;
use crate::tests::{on_every_place, store};
use crate::{self as chat, Note, RequestState, Sent, Target, Themes, View, Work};

pub(crate) fn tools(machine: &StandIn) -> Toolbox {
    chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &machine.desk)
}

pub(crate) fn say(files: &Arc<dyn Store>, machine: &StandIn, agent: &str, said: &str, answers: &[&str]) -> Sent {
    let model = Arc::new(Scripted::new(answers.iter().copied()));
    pollster::block_on(chat::send(files, &tools(machine), model, agent, said, &chat::Stop::default()))
}

pub(crate) fn seen(files: &Arc<dyn Store>, machine: &StandIn, agent: &str) -> View {
    pollster::block_on(chat::view(files, &tools(machine), Arc::new(Scripted::new([""; 0])), agent, "")).unwrap()
}

/// Every message kept, as a page shows them.
pub(crate) fn told(files: &Arc<dyn Store>, machine: &StandIn, agent: &str) -> String {
    chat::history(files, &tools(machine), agent).unwrap().into_iter().map(|message| message.words + "\n").collect()
}

pub(crate) fn prompts(sent: &Sent) -> Vec<&str> {
    sent.steps.iter().filter(|(what, _)| what == "prompt").map(|(_, text)| text.as_str()).collect()
}

/// An agent with files and a terminal, and no phases, whose folder was looked at when it was new.
fn with_ada() -> Arc<dyn Store> {
    let files = store();
    chat::new_chat(&files, "ada", "Build.").unwrap();
    chat::agents::settled(&files, "ada", None).unwrap();
    files
}

const PROGRAM: &str = "print(\"one, (two\")\nprint('it]')";

/// The answer after one that called something: what that gave is read first.
const THEN_OK: &str = "think [y]\nact [reply(ok)]";

#[test]
fn a_file_written_is_open_in_the_next_prompt_and_runs() {
    let (files, machine) = (with_ada(), StandIn::new("written"));
    let write = format!("think [x]\nact [files.write(./src/app.py, <<<\n{PROGRAM}\n>>>), terminal.run(python3 src/app.py)]");
    let sent = say(&files, &machine, "ada", "go", &[&write, "think [x]\nact [reply(done)]"]);
    let last = prompts(&sent)[1];
    assert!(last.contains(&format!("### src/app.py\n<<<\n{PROGRAM}\n>>>")), "{last}");
    assert!(last.contains("src/\nsrc/app.py (32 bytes, open)"), "{last}");
    assert!(last.contains("terminal.run(python3 src/app.py) → instance 1: one, (two · it] · [exit 0]"), "{last}");
    assert!(last.contains("files.write(./src/app.py, (all 2 lines)) → instance 1: wrote src/app.py"), "{last}");
    assert_eq!(std::fs::read_to_string(machine.folder("dev/ada/src/app.py")).unwrap(), format!("{PROGRAM}\n"));
    machine.end();
}

#[test]
fn what_is_open_is_read_back_from_the_history_and_a_page_starts_no_machine() {
    let (files, machine) = (with_ada(), StandIn::new("replayed"));
    let answer = "think [x]\nact [files.write({\"path\": \"a.txt\", \"text\": \"one, \\\"two\\\"\\n\"}), files.write(src/b.txt, two), skills.close(src/b.txt), skills.close(src/b.txt), files.open(src)]";
    say(&files, &machine, "ada", "go", &[answer, THEN_OK]).reply.unwrap();
    let told = told(&files, &machine, "ada");
    assert!(told.contains("closed src/b.txt") && told.contains("src/b.txt is not open"), "{told}");
    let looked = machine.asked.lock().unwrap().len();
    let folder = seen(&files, &machine, "ada").folder.unwrap();
    assert_eq!(machine.asked.lock().unwrap().len(), looked);
    assert_eq!(folder.path, "dev/ada");
    pollster::block_on(chat::wake(&files, &tools(&machine), "ada")).unwrap();
    assert_eq!(machine.asked.lock().unwrap().iter().rfind(|work| !matches!(work, Work::Runs { .. })), Some(&Work::Look { folder: "/home/user/dev/ada".into(), expanded: vec!["src".into()], open: vec!["a.txt".into()], needs: None }));
    let entries: Vec<(String, bool, bool)> = seen(&files, &machine, "ada").folder.unwrap().entries.into_iter().map(|entry| (entry.path, entry.is_folder, entry.is_open)).collect();
    assert_eq!(entries, [("a.txt".to_string(), false, true), ("src".to_string(), true, true), ("src/b.txt".to_string(), false, false)]);
    machine.end();
}

/// The next request begins with nothing open, and with what was said; one after a question goes on with
/// the goal and all that is open. The page shows both.
#[test]
fn a_reached_goal_closes_its_files_and_one_that_waits_for_the_person_keeps_them() {
    let (files, machine) = (with_ada(), StandIn::new("goal"));
    let write = "think [x]\nact [goal.write(a.txt has a line), files.write(a.txt, one line)]";
    say(&files, &machine, "ada", "Write a.txt.", &[write, "think [x]\nact [reply(Shall it have a title?)]"]).reply.unwrap();
    let waits = seen(&files, &machine, "ada").holds;
    assert_eq!((waits.goal.as_deref(), waits.open().as_str(), waits.actions), (Some("a.txt has a line"), "files, a.txt", 1));

    let sent = say(&files, &machine, "ada", "No.", &["think [x]\nact [reply(It is as it was.)]"]);
    let prompt = prompts(&sent)[0];
    assert!(prompt.contains("# Goal\na.txt has a line") && prompt.contains("### a.txt\n") && prompt.contains("You wrote # Goal before the person said"), "{prompt}");
    let over = seen(&files, &machine, "ada");
    assert_eq!((over.holds.goal, over.holds.open.len(), over.holds.actions), (None, 0, 0));
    assert_eq!(over.history.last().unwrap().reply.as_deref(), Some("It is as it was."), "the last thing on the page is the reply");

    let sent = say(&files, &machine, "ada", "Thanks.", &["think [x]\nact [reply(Gladly.)]"]);
    let prompt = prompts(&sent)[0];
    assert!(!prompt.contains("### a.txt") && !prompt.contains("a.txt has a line") && prompt.contains("person: No.") && prompt.contains("It is as it was."), "{prompt}");
    machine.end();
}

#[test]
fn an_open_file_is_shown_as_it_is_now_and_one_that_has_gone_says_so() {
    let (files, machine) = (with_ada(), StandIn::new("fresh"));
    let answers = [
        "think [x]\nact [files.write(a.txt, one), files.write(b.txt, two)]",
        "think [x]\nact [files.edit(a.txt, <<<\none\n>>>, <<<\nthree\n>>>), terminal.run(rm b.txt)]",
        "think [x]\nact [files.edit(a.txt, one, four), files.open(c.txt), files.open(../bo/x)]",
        "think [x]\nact [reply(ok)]",
    ];
    let sent = say(&files, &machine, "ada", "go", &answers);
    let last = prompts(&sent)[3];
    assert!(last.contains("### a.txt\n<<<\nthree\n>>>"), "{last}");
    assert!(last.contains("### b.txt\n(it is not there any more."), "{last}");
    assert!(last.contains("error: instance 1: a.txt: the old text is not in it"), "{last}");
    assert!(last.contains("error: c.txt is not there. Your folder has: a.txt"), "{last}");
    assert!(last.contains("error: ../bo/x is not in your folder"), "{last}");
    machine.end();
}

#[test]
fn a_folder_that_cannot_be_looked_at_is_told_and_the_work_goes_on() {
    let files = with_ada();
    chat::agents::set(&files, "ada", "folder", "dev/ada").unwrap();
    let tools = chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &chat::Desk::closed());
    let sent = pollster::block_on(chat::send(&files, &tools, Arc::new(Scripted::new(["think [x]\nact [skills.open(files)]", "think [x]\nact [reply(ok)]"])), "ada", "go", &chat::Stop::default()));
    assert!(prompts(&sent)[1].contains("could not be looked at just now: no app is open behind this chat"), "{}", prompts(&sent)[1]);
    assert_eq!(sent.reply.unwrap(), "ok");
}

/// The first prompt with a skill for files says what is in the folder. What the agent has never read is shown and
/// not written over; asked for once more, it is written.
#[test]
fn a_file_that_was_there_is_read_before_it_is_written_over() {
    let (files, machine) = (store(), StandIn::new("unread"));
    std::fs::create_dir_all(machine.folder("dev/chat")).unwrap();
    std::fs::write(machine.folder("dev/chat/clock.py"), "HOUR = 12\n").unwrap();
    chat::agents::settled(&files, "chat", None).unwrap();
    let write = "think [x]\nact [files.write(clock.py, HOUR = 24)]";
    let sent = say(&files, &machine, "chat", "Mend it.", &["think [x]\nact [goal.write(It is right.), skills.open(files)]", write, write, THEN_OK]);
    let prompts = prompts(&sent);
    assert!(prompts[1].contains("In the folder:\nclock.py (10 bytes)"), "{}", prompts[1]);
    assert!(prompts[2].contains("nothing was written: clock.py is there already") && prompts[2].contains("### clock.py\n<<<\nHOUR = 12\n>>>"), "{}", prompts[2]);
    assert!(prompts[3].contains("HOUR = 24"), "{}", prompts[3]);
    machine.end();
}

/// Of an edit whose old text is not there, the reason stands in the file: it is shown.
#[test]
fn a_change_that_misses_opens_the_file_it_was_meant_for() {
    let (files, machine) = (with_ada(), StandIn::new("misses"));
    std::fs::create_dir_all(machine.folder("dev/ada")).unwrap();
    std::fs::write(machine.folder("dev/ada/clock.py"), "HOUR = 12\n").unwrap();
    let miss = "think [x]\nact [files.edit(clock.py, HOURS = 1, HOURS = 2)]";
    let sent = say(&files, &machine, "ada", "Mend it.", &[miss, miss, THEN_OK]);
    let prompts = prompts(&sent);
    assert!(prompts[1].contains("the old text is not in it, to the letter. Its text is in # Open now") && prompts[1].contains("### clock.py\n<<<\nHOUR = 12\n>>>"), "{}", prompts[1]);
    assert!(prompts[2].contains("to the letter\n"), "said once: {}", prompts[2]);
    machine.end();
}

/// As the tool says it is called, with nothing between the two commas.
#[test]
fn an_edit_with_no_old_text_adds_at_the_end() {
    let (files, machine) = (with_ada(), StandIn::new("adds"));
    let sent = say(&files, &machine, "ada", "Go.", &["think [x]\nact [files.edit(a.txt, , \"one\"), files.edit(a.txt, , two), files.edit(a.txt, one)]", THEN_OK]);
    let prompt = prompts(&sent)[1];
    assert!(prompt.contains("### a.txt\n<<<\none\ntwo\n>>>") && prompt.contains("write it with 3 parts"), "{prompt}");
    machine.end();
}

/// What is too long for the prompt is told by its parts, and one of them can be opened; as the file is then.
#[test]
fn of_a_long_file_a_part_is_opened_and_one_with_no_room_says_what_begins_where() {
    let (files, machine) = (with_ada(), StandIn::new("parts"));
    let functions: Vec<String> = (1..=900).map(|n| format!("def part_{n}():\n    return {n}\n\n")).collect();
    std::fs::create_dir_all(machine.folder("dev/ada")).unwrap();
    std::fs::write(machine.folder("dev/ada/long.py"), functions.concat()).unwrap();
    let run = |answers: &[&str]| {
        let model = Arc::new(crate::tests::Small(Scripted::new(answers.iter().copied())));
        pollster::block_on(chat::send(&files, &tools(&machine), model, "ada", "go", &chat::Stop::default()))
    };
    let sent = run(&["think [x]\nact [files.open(long.py)]", "think [x]\nact [files.open(long.py, 4-6), files.open(long.py, 9-4)]", "think [x]\nact [terminal.run(sed -i.bak s/part_2/two/ long.py)]", THEN_OK]);
    let prompts = prompts(&sent);
    assert!(prompts[1].contains("It has 2700 lines.") && prompts[1].contains("1: def part_1():") && !prompts[1].contains("### long.py"), "{}", prompts[1]);
    assert!(prompts[2].contains("### long.py\n(lines 4 to 6 of 2700)\n<<<\ndef part_2():\n    return 2\n>>>") && prompts[2].contains("9-4 are no lines"), "{}", prompts[2]);
    assert!(prompts[3].contains("(lines 4 to 6 of 2700)\n<<<\ndef two():"), "{}", prompts[3]);
    machine.end();
}

#[test]
fn when_too_much_is_open_the_first_opened_give_way() {
    let (files, machine) = (with_ada(), StandIn::new("full"));
    std::fs::create_dir_all(machine.folder("dev/ada")).unwrap();
    std::fs::write(machine.folder("dev/ada/long.txt"), "x".repeat(40_000)).unwrap();
    std::fs::write(machine.folder("dev/ada/more.txt"), "y".repeat(30_000)).unwrap();
    let sent = say(&files, &machine, "ada", "go", &["think [x]\nact [files.open(long.txt), files.open(more.txt)]", "think [x]\nact [reply(ok)]"]);
    let last = prompts(&sent)[1];
    assert!(last.contains("### long.txt\n(its 40000 characters are not shown"), "{}", &last[..2000]);
    assert!(last.contains("### more.txt\n<<<\nyyy"));
    machine.end();
}

#[test]
fn what_is_remembered_is_in_every_prompt_and_a_cleared_chat_keeps_it() {
    let (files, machine) = (with_ada(), StandIn::new("memory"));
    let answer = "think [x]\nact [memory.add(person, likes tea, not coffee), memory.add(notes, run sh test.sh), memory.add(cats, x), memory.remove(notes, test.sh)]";
    say(&files, &machine, "ada", "go", &[answer, THEN_OK]).reply.unwrap();
    assert!(told(&files, &machine, "ada").contains("it is about `notes` or `person`"));
    chat::clear(&files, "ada").unwrap();
    assert_eq!((chat::agents::note(&files, "ada", Note::Person), chat::agents::note(&files, "ada", Note::Work)), ("- likes tea, not coffee".to_string(), String::new()));
    assert!(seen(&files, &machine, "ada").rendered.contains("## memory\nYour notes:\n(nothing yet)\nThe person:\n- likes tea, not coffee"));
    chat::agents::set(&files, "ada", "memory", "off").unwrap();
    assert!(!seen(&files, &machine, "ada").rendered.contains("## memory"));
    machine.end();
}

#[test]
fn a_folder_is_looked_at_only_once_it_is_worked_in_or_when_the_agents_file_names_it() {
    let (files, machine) = (with_ada(), StandIn::new("hello"));
    let sent = say(&files, &machine, "ada", "hello", &["think [x]\nact [reply(Hello.)]"]);
    assert!(!prompts(&sent)[0].contains("## files"));
    pollster::block_on(chat::wake(&files, &tools(&machine), "ada")).unwrap();
    assert_eq!(*machine.asked.lock().unwrap(), []);
    // The person's own button starts the machine for it all the same.
    pollster::block_on(chat::start(&files, &tools(&machine), "ada")).unwrap();
    assert!(!machine.asked.lock().unwrap().is_empty());
    // In the same request, the prompt after the first command has the folder.
    let sent = say(&files, &machine, "ada", "go", &["think [x]\nact [terminal.run(touch a.txt)]", "think [x]\nact [reply(ok)]"]);
    assert!(prompts(&sent)[1].contains("a.txt (0 bytes)"));
    pollster::block_on(chat::wake(&files, &tools(&machine), "builder")).unwrap();
    assert!(machine.folder("dev/builder").exists());
    machine.end();
}

#[test]
fn what_the_person_opens_is_open_for_an_agent_that_works_and_stays_so() {
    let (files, machine) = (with_ada(), StandIn::new("by-the-person"));
    chat::agents::set(&files, "ada", "folder", "dev/ada").unwrap();
    std::fs::create_dir_all(machine.folder("dev/ada/src")).unwrap();
    std::fs::write(machine.folder("dev/ada/src/a.txt"), "one").unwrap();
    let engine = chat::engine(&files, &tools(&machine), "ada", Arc::new(Scripted::new(["think [x]\nact [files.write(b.txt, two)]", "think [x]\nact [reply(ok)]"]))).unwrap();
    let (store, box_of_tools) = (files.clone(), tools(&machine));
    let shown: Arc<Mutex<Vec<String>>> = Arc::default();
    let kept = shown.clone();
    let mut engine = engine.watching(move |what, text| match what {
        // Between two prompts, as a person would.
        "the model's words" if kept.lock().unwrap().len() == 1 => {
            chat::open_for(&store, &box_of_tools, "ada", "/home/user/dev/ada/src/a.txt", false).unwrap();
            chat::open_for(&store, &box_of_tools, "ada", "src", true).unwrap();
        }
        "prompt" => kept.lock().unwrap().push(text.to_string()),
        _ => {}
    });
    pollster::block_on(engine.run("go")).unwrap();
    drop(engine);
    let last = shown.lock().unwrap()[1].clone();
    assert!(last.contains("### src/a.txt\n<<<\none\n>>>") && last.contains("### b.txt\n<<<\ntwo\n>>>"), "{last}");
    assert!(last.contains("files.open(src/a.txt) → opened src/a.txt, by the person"), "{last}");
    chat::close_for(&files, &tools(&machine), "ada", "src/a.txt").unwrap();
    let open: Vec<String> = seen(&files, &machine, "ada").folder.unwrap().entries.into_iter().filter(|entry| entry.is_open).map(|entry| entry.path).collect();
    assert_eq!(open, ["b.txt", "src"]);
    assert!(chat::open_for(&files, &tools(&machine), "ada", "../bo/x", false).is_err());
    machine.end();
}

/// A server on a port the system gives it, so that tests can run side by side.
const SERVER: &str = "python3 -c \"import http.server as h; s = h.HTTPServer(('127.0.0.1', 0), h.SimpleHTTPRequestHandler); print('ready', flush=True); s.serve_forever()\"";

#[test]
fn a_command_that_goes_on_is_told_of_in_every_prompt_until_it_is_stopped() {
    let (files, machine) = (with_ada(), StandIn::new("goes-on"));
    let start = format!("think [x]\nact [files.write(index.html, <<<\n<h1>Boats</h1>\n>>>), terminal.start(web, <<<\n{SERVER}\n>>>), terminal.start(bad, exit 3)]");
    let answers = [&start, "think [x]\nact [terminal.suspend(web)]", "think [x]\nact [terminal.resume(web), terminal.output(web), terminal.stop(web), terminal.stop(cat)]", "think [x]\nact [reply(ok)]"];
    let sent = say(&files, &machine, "ada", "go", &answers);
    let shown = prompts(&sent);
    assert!(shown[1].contains("- web: running, on port ") && shown[1].contains("\n    ready"), "{}", shown[1]);
    assert!(shown[1].contains("error: instance 1: bad ended at once with exit code 3"), "{}", shown[1]);
    assert!(shown[2].contains("- web: suspended, "), "{}", shown[2]);
    assert!(shown[3].contains("- web: ended with exit code 137") && shown[3].contains("nothing was started as cat"), "{}", shown[3]);
    assert_eq!(seen(&files, &machine, "ada").folder.unwrap().runs.iter().map(|run| (run.name.as_str(), run.state.as_str())).collect::<Vec<_>>(), [("bad", "ended"), ("web", "ended")]);
    machine.end();
}

#[test]
fn a_page_the_app_serves_is_looked_at() {
    let (files, machine) = (with_ada(), StandIn::new("preview"));
    chat::agents::set(&files, "ada", "tools", "files, terminal, preview").unwrap();
    let start = format!("think [x]\nact [preview.look(), files.write(index.html, <<<\n<h1>Boats</h1>\n>>>), terminal.start(web, <<<\n{SERVER}\n>>>), preview.look(/, 390), preview.press(Add), preview.fill(#name, A boat, red)]");
    let sent = say(&files, &machine, "ada", "go", &[&start, "think [x]\nact [reply(ok)]"]);
    let last = prompts(&sent)[1];
    assert!(last.contains("preview.look() → error: instance 1: nothing answers on a port"), "{last}");
    assert!(last.contains("<h1>Boats</h1> · status 200"), "{last}");
    let asked = machine.asked.lock().unwrap().clone();
    assert!(asked.contains(&Work::Preview { folder: "/home/user/dev/ada".into(), port: None, path: Some("/".into()), width: Some(390) }));
    assert!(asked.contains(&Work::Press { folder: "/home/user/dev/ada".into(), on: Target::Words("Add".into()) }));
    assert!(asked.contains(&Work::Fill { folder: "/home/user/dev/ada".into(), on: Target::Selector("#name".into()), text: "A boat, red".into() }));
    machine.end();
}

#[test]
fn two_agents_each_serve_a_page_under_one_name_and_each_sees_and_stops_its_own() {
    let (files, machine) = (with_ada(), StandIn::new("two-serve"));
    chat::new_chat(&files, "bo", "Build.").unwrap();
    chat::agents::settled(&files, "bo", None).unwrap();
    let serves = |agent: &str, heading: &str| {
        chat::agents::set(&files, agent, "tools", "files, terminal, preview").unwrap();
        let start = format!("think [x]\nact [files.write(index.html, <<<\n<h1>{heading}</h1>\n>>>), terminal.start(web, python3 -m http.server $PORT --bind 127.0.0.1)]");
        let sent = say(&files, &machine, agent, "go", &[&start, "think [x]\nact [preview.look()]", "think [x]\nact [reply(ok)]"]);
        prompts(&sent)[2].to_string()
    };
    let (ada, bo) = (serves("ada", "Boats"), serves("bo", "Cars"));
    assert!(ada.contains("<h1>Boats</h1> · status 200"), "{ada}");
    assert!(bo.contains("<h1>Cars</h1> · status 200") && !bo.contains("Boats"), "{bo}");
    // Its port is told, and is the one its server listens on.
    let port = bo.split_once("$PORT is ").unwrap().1.split_once(' ').unwrap().0;
    assert!(bo.contains(&format!("- web: running, on port {port}: ")) && bo.matches("- web: ").count() == 1, "{bo}");
    let sent = say(&files, &machine, "ada", "go", &[&format!("think [x]\nact [preview.look(:{port}/), terminal.stop(web)]"), "think [x]\nact [reply(ok)]"]);
    assert!(prompts(&sent)[1].contains(&format!("nothing of your folder answers on port {port}")), "{}", prompts(&sent)[1]);
    assert_eq!(seen(&files, &machine, "bo").folder.unwrap().runs[0].state, "running");
    machine.end();
}

#[test]
fn a_stop_ends_the_command_that_runs_and_makes_no_call_after_it() {
    let (files, machine) = (with_ada(), StandIn::new("stopped"));
    let stop = chat::Stop::default();
    let person = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(500));
        person.now();
    });
    let began = std::time::Instant::now();
    let model = Arc::new(Scripted::new(["think [x]\nact [terminal.run(sleep 60), files.write(a.txt, one)]"]));
    let sent = pollster::block_on(chat::send(&files, &tools(&machine), model, "ada", "go", &stop));
    assert_eq!((sent.state(), seen(&files, &machine, "ada").ended), (RequestState::Stopped, Some(RequestState::Stopped)));
    assert!(told(&files, &machine, "ada").contains("terminal.run(sleep 60) → error: the person stopped it"));
    // The machine ends the command too: it answers the next work at once.
    pollster::block_on(chat::wake(&files, &tools(&machine), "ada")).unwrap();
    assert!(began.elapsed() < std::time::Duration::from_secs(10));
    assert!(!machine.folder("dev/ada/a.txt").exists());
    machine.end();
}

/// A request that is stopped after a moment, with a machine that answers only what `answers` picks
/// and lets everything else wait: how it ended, how long that took, and what the machine was asked.
fn stopped_while_the_machine_waits(answer: &'static str, answers: fn(&Work) -> bool) -> (chat::RequestState, std::time::Duration, Vec<Work>) {
    let (files, (desk, mut wishes)) = (with_ada(), chat::desk::desk());
    // Its folder is looked at before every prompt.
    chat::agents::set(&files, "ada", "folder", "dev/ada").unwrap();
    let tools = chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &desk);
    let machine = std::thread::spawn(move || {
        let (mut asked, mut waiting) = (Vec::new(), Vec::new());
        while let Ok(chat::Request { wish: chat::Wish::Work(_, work), answer, .. }) = pollster::block_on(wishes.recv()) {
            if answers(&work) { answer.give(Err("nothing is there yet".into())) } else { waiting.push(answer) }
            asked.push(work);
        }
        asked
    });
    let stop = chat::Stop::default();
    let person = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        person.now();
    });
    let began = std::time::Instant::now();
    let sent = pollster::block_on(chat::send(&files, &tools, Arc::new(Scripted::new([answer])), "ada", "go", &stop));
    drop((desk, tools));
    (sent.state(), began.elapsed(), machine.join().unwrap())
}

#[test]
fn a_stop_does_not_wait_for_a_machine_that_still_starts() {
    let (ended, took, asked) = stopped_while_the_machine_waits("think [x]\nact [reply(Hi.)]", |_| false);
    assert_eq!(ended, RequestState::Stopped);
    assert!(took < std::time::Duration::from_secs(5) && !asked.is_empty(), "{took:?} {asked:?}");
}

#[test]
fn a_stop_lets_go_of_a_command_that_waits_for_its_tools_and_makes_none_of_the_answers_other_calls() {
    let answer = "think [x]\nact [files.write(a.txt, one), terminal.run(python3 slow.py), files.write(b.txt, two), terminal.run(sh test.sh)]";
    let (ended, took, asked) = stopped_while_the_machine_waits(answer, |work| !matches!(work, Work::Run { .. }));
    assert_eq!(ended, RequestState::Stopped);
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    let runs: Vec<&Work> = asked.iter().filter(|work| matches!(work, Work::Run { .. })).collect();
    assert!(matches!(runs[..], [Work::Run { command, .. }] if command == "python3 slow.py"), "{asked:?}");
    assert!(!asked.iter().any(|work| matches!(work, Work::Write { path, .. } if path == "b.txt")), "{asked:?}");
}

#[test]
fn how_a_request_ended_is_kept_wherever_the_chat_is() {
    let tools = chat::toolbox(Arc::new(Mutex::new(Themes::of(Vec::new()))), &chat::Desk::closed());
    on_every_place(|files| {
        let ended = |answers: &[&str]| {
            let model = Arc::new(Scripted::new(answers.iter().copied()));
            pollster::block_on(chat::send(files, &tools, model.clone(), "chat", "hi", &chat::Stop::default()));
            let view = pollster::block_on(chat::view(files, &tools, model, "chat", "")).unwrap();
            assert!(view.history.iter().all(|message| message.role != engine::Role::Ended) && !view.rendered.contains("[ended]"));
            view.ended.unwrap()
        };
        assert_eq!(ended(&["think [x]\nact [reply(Hi.)]"]), RequestState::Replied);
        assert!(matches!(ended(&["no", "no", "no", "no"]), RequestState::Unread(why) if why.contains("missing key")));
        assert!(matches!(ended(&[]), RequestState::Failed(why) if why.contains("no answers left")));
    });
}

#[test]
fn a_new_agent_starts_no_machine_and_takes_a_free_folder_when_it_first_works_there() {
    let (files, machine) = (store(), StandIn::new("left"));
    std::fs::create_dir_all(machine.folder("dev/ada")).unwrap();
    std::fs::write(machine.folder("dev/ada/old.txt"), "of a deleted one").unwrap();
    chat::agents::duplicate(&files, "builder", "ada").unwrap();
    pollster::block_on(chat::wake(&files, &tools(&machine), "ada")).unwrap();
    say(&files, &machine, "ada", "hello", &["think [x]\nact [reply(Hello.)]"]).reply.unwrap();
    assert_eq!(*machine.asked.lock().unwrap(), []);
    assert_eq!(seen(&files, &machine, "ada").folder.unwrap().path, "dev/ada", "the one it would have");

    // It was told that one: a command that names it is not run in another.
    let answers = ["think [x]\nact [terminal.run(ls /home/user/dev/ada), files.write(a.txt, one)]", "think [x]\nact [reply(ok)]"];
    let sent = say(&files, &machine, "ada", "go", &answers);
    let last = prompts(&sent)[1];
    assert!(last.contains("your folder is /home/user/dev/ada-2. Write it again") && last.contains("Your folder is /home/user/dev/ada-2.") && !last.contains("old.txt"), "{last}");
    assert!(machine.folder("dev/ada-2/a.txt").exists() && !machine.folder("dev/ada/a.txt").exists());
    // What it wrote itself moves it nowhere, in a page opened anew either.
    pollster::block_on(chat::settle(&files, &tools(&machine), "ada")).unwrap();
    assert_eq!(seen(&files, &machine, "ada").folder.unwrap().path, "dev/ada-2");
    machine.end();
}

#[test]
fn a_new_agents_folder_is_its_own_when_that_is_free_and_the_chosen_one_when_it_has_one() {
    let (files, machine) = (store(), StandIn::new("free"));
    for name in ["ada", "bo"] {
        chat::new_chat(&files, name, "Build.").unwrap();
    }
    pollster::block_on(chat::settle(&files, &tools(&machine), "ada")).unwrap();
    say(&files, &machine, "ada", "go", &["think [x]\nact [files.write(a.txt, one)]", THEN_OK]).reply.unwrap();
    assert_eq!(seen(&files, &machine, "ada").folder.unwrap().path, "dev/ada");
    chat::agents::set(&files, "bo", "folder", "dev/ada").unwrap();
    pollster::block_on(chat::settle(&files, &tools(&machine), "bo")).unwrap();
    assert_eq!(seen(&files, &machine, "bo").folder.unwrap().path, "dev/ada");
    machine.end();
}

