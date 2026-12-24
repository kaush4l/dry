//! Made-up runs of the super agent: each answer of the one model is written here, in order.

use std::sync::Arc;

use engine::Scripted;

use super::*;
use crate::building::tools;
use crate::quest::work::Rest;
use crate::quest::{asks::Waiting, give};
use crate::stand_in::StandIn;
use crate::tests::store;
use crate::{Choices, Settings, roles};

struct Run {
    machine: StandIn,
    hands: Option<Hands>,
    files: Arc<dyn Store>,
    name: String,
}

const WRITE: &str = "think [x]\nact [files.write(a.py, one)]";
const DONE: &str = "think [x]\nact [reply(wrote a.py)]";
const TRY: &str = "think [x]\nact [terminal.run(cat a.py)]";
const RIGHT: &str = "think [x]\nact [reply(right: cat a.py gave it)]";

fn start(form: &str) -> String {
    format!("think [x]\nact [job.start(<<<\n{form}\n>>>)]")
}

fn reply(words: &str) -> String {
    format!("think [x]\nact [reply({words})]")
}

impl Run {
    fn new(test: &str, wants: &str, answers: &[&str]) -> Run {
        let (files, machine) = (store(), StandIn::new(test));
        files.write(roles::KIND, "tiny", &crate::values(&[("description", "Builds small things"), ("tools", "files, terminal"), ("instructions", "Build.")])).unwrap();
        let name = give(&files, wants, &[]).unwrap().name;
        let run = Run { hands: None, machine, files, name };
        run.with(answers)
    }

    /// The same, the model going on with these answers.
    fn with(mut self, answers: &[&str]) -> Run {
        let script = Arc::new(Scripted::new(answers.iter().copied()));
        let app = Settings { base: "http://127.0.0.1:1/v1".into(), model: "app".into(), ..Settings::default() };
        let hands = Hands::new(self.files.clone(), tools(&self.machine), Choices::only(app), Arc::new(|| Box::pin(async {})));
        self.hands = Some(Hands { asking: Arc::new(move |_, _| script.clone()), desk: self.machine.desk.clone(), ..hands }.led());
        self
    }

    fn go(&self) -> Rest {
        pollster::block_on(self.hands.as_ref().unwrap().go(&self.name)).unwrap()
    }

    fn quest(&self) -> Quest {
        quest(&self.files, &self.name).unwrap()
    }

    fn job(&self) -> Job {
        jobs(&self.files, &self.name).unwrap().remove(0)
    }

    fn turns(&self) -> Vec<(String, u32)> {
        self.quest().turns.into_iter().map(|turn| (turn.role, turn.calls)).collect()
    }

    fn said(&self, chat: &str) -> String {
        self.files.messages(chat).unwrap().into_iter().map(|message| message.words + "\n").collect()
    }

    fn end(mut self) {
        self.hands = None;
        self.machine.end();
    }
}

fn turns(of: &[(&str, u32)]) -> Vec<(String, u32)> {
    of.iter().map(|(role, calls)| (role.to_string(), *calls)).collect()
}

#[test]
fn a_question_is_answered_in_one_call_and_nothing_is_started() {
    let run = Run::new("known", "What is a palindrome?", &[&reply("A word that reads the same both ways. Anna is one. So is level.")]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.turns(), turns(&[("super-agent", 1)]));
    assert!(jobs(&run.files, &run.name).unwrap().is_empty());
    let told = run.quest().told.unwrap();
    assert_eq!((told.nutshell.as_str(), told.answer.as_str()), ("A word that reads the same both ways. Anna is one.", "A word that reads the same both ways. Anna is one. So is level."));
    assert_eq!(run.go(), Rest::Nothing, "it has ended");
    assert_eq!(crate::agents(&run.files), ["builder", "chat", "lead"], "it is none of the Chat page's");
    run.end();
}

/// It said that the work had begun, and nothing had.
#[test]
fn a_reply_after_a_start_that_was_refused_ends_nothing() {
    let form = |by: &str| start(&format!("- item: The counter\n  - by: {by}\n  - done when: a.py is there"));
    let says = reply("I have started the work.");
    let run = Run::new("refused", "Make a counter.", &[&form("wizard"), &says, &form("tiny"), WRITE, DONE, TRY, RIGHT, &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.turns(), turns(&[("super-agent", 3), ("tiny", 2), ("tester", 2), ("super-agent", 1)]));
    assert!(run.said(&format!("{}.1", run.name)).contains("Nothing was started"));
    run.end();
    // It stays with it: the person hears that nothing began, and what it said.
    let run = Run::new("refused-twice", "Make a counter.", &[&form("wizard"), &says, &says]);
    let problem = pollster::block_on(run.hands.as_ref().unwrap().go(&run.name)).unwrap_err().to_string();
    assert!(problem.contains("wizard") && problem.contains("I have started the work."), "{problem}");
    assert!(run.quest().ended.is_none() && run.quest().told.is_none());
    run.end();
}

#[test]
fn a_model_without_an_answer_at_the_start_is_asked_again_a_little_later() {
    let mut run = Run::new("late", "What is a palindrome?", &[]);
    let (silent, speaks) = (Arc::new(Scripted::new([""; 0])), Arc::new(Scripted::new([reply("It reads the same both ways.")])));
    let (asked, paused) = (std::rc::Rc::new(std::cell::Cell::new(0)), std::rc::Rc::new(std::cell::Cell::new(0)));
    let (counts, waits) = (asked.clone(), paused.clone());
    let asking: crate::quest::work::Asking = Arc::new(move |_, _| {
        counts.set(counts.get() + 1);
        if counts.get() == 1 { silent.clone() } else { speaks.clone() }
    });
    let pause: crate::quest::work::Pause = Arc::new(move || {
        waits.set(waits.get() + 1);
        Box::pin(async {})
    });
    let hands = Hands { lead: None, ..run.hands.take().unwrap() };
    run.hands = Some(Hands { asking, pause, ..hands }.led());
    assert_eq!((run.go(), asked.get(), paused.get()), (Rest::Ended, 2, 1));
    run.end();
}

#[test]
fn it_has_the_quest_its_job_and_its_memory_and_no_tool_of_those_who_work() {
    let run = Run::new("rights", "Make a file.", &["think [x]\nact [files.write(a.py, x), terminal.run(ls), theme.list(), memory.add(person, likes short names)]", &reply("ok")]);
    run.go();
    let said = run.said(&format!("{}.1", run.name));
    for tool in ["files.write", "terminal.run", "theme.list"] {
        assert!(said.contains(&format!("error: no tool named {tool}")), "{tool}: {said}");
    }
    assert!(run.files.note(SUPER_AGENT, crate::Note::Person).unwrap().contains("likes short names"), "it is there in the next quest");
    // Neither it nor who writes the summary can be given an item.
    let given: Vec<String> = for_items(&run.files, &tools(&run.machine)).into_iter().map(|role| role.name).collect();
    assert_eq!(given, ["app", "builder", "designer", "tester", "tiny"]);
    run.end();
}

#[test]
fn an_overlooked_wish_comes_back_before_the_work_begins_and_the_list_is_one_call() {
    let half = start("- item: The counter\n  - from: 1\n  - by: tiny\n  - done when: a.py is there");
    let whole = start("- never: touch b.py\n- item: The counter\n  - from: 1, 2\n  - by: tiny\n  - done when: a.py is there and loud");
    let run = Run::new("overlooked", "Make a counter. Make it loud.", &[&half, &whole, WRITE, DONE, TRY, RIGHT, &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.turns(), turns(&[("super-agent", 2), ("tiny", 2), ("tester", 2), ("super-agent", 1)]));
    let said = run.said(&format!("{}.1", run.name));
    assert!(said.contains("1. Make a counter.\n2. Make it loud.") && said.contains("- tiny: Builds small things") && !said.contains("- summary:"), "{said}");
    assert!(said.contains("Make it loud.\n") && said.contains("error: "), "{said}");
    assert_eq!((run.quest().never, run.job().looked_back), (vec!["touch b.py".to_string()], true));
    // One item needs nobody to write about it: who made it and who tried it say it themselves.
    let told = run.quest().told.unwrap();
    assert_eq!([told.nutshell, told.made, told.proved], ["Done, and tried by the tester: The counter [1.1].", "wrote a.py [1.1]", "cat a.py gave it [1.1]"]);
    run.end();
}

#[test]
fn what_is_asked_is_asked_together_and_once_and_the_answers_are_told() {
    let ask = "think [x]\nact [quest.ask(Which colour?, it is printed, <<<\n- Red: it is red\n- Blue: it is blue\n>>>), quest.ask(How large?, it is cut once, <<<\nA4: fits a printer\nA3: does not\n>>>)]";
    let run = Run::new("asks", "Make a sign.", &[ask]);
    assert_eq!(run.go(), Rest::NeedsYou);
    let quest = run.quest();
    assert_eq!((run.turns(), quest.questions.len(), quest.questions[1].answers[0].to.as_str()), (turns(&[("super-agent", 1)]), 2, "fits a printer"));
    assert_eq!((run.go(), run.turns().len()), (Rest::NeedsYou, 1), "no model is asked while it waits");
    Waiting::default().answer(&run.files, &run.name, 0, 1).unwrap();
    assert_eq!(run.go(), Rest::NeedsYou);
    Waiting::default().answer(&run.files, &run.name, 1, 0).unwrap();
    let run = run.with(&["think [x]\nact [quest.ask(And now?, x, <<<\na: b\nc: d\n>>>)]", &reply("It cannot be printed here.")]);
    assert_eq!(run.go(), Rest::Ended);
    let said = run.said(&format!("{}.2", run.name));
    assert!(said.contains("- Which colour? Blue") && said.contains("- How large? A4") && said.contains("error: no tool named quest.ask"), "{said}");
    run.end();
}

#[test]
fn a_question_that_has_to_be_looked_up_is_one_item_without_a_tester_or_a_summary() {
    let form = start("- item: What is in a.txt\n  - by: tiny\n  - done when: its words are told\n  - question: yes");
    let run = Run::new("look-up", "What is in a.txt?", &[&form, "think [x]\nact [files.open(a.txt)]", &reply("It says hello. That is all of it. There is no more.")]);
    let folder = run.machine.folder(&format!("quests/{}", run.name));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.txt"), "hello").unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.turns(), turns(&[("super-agent", 1), ("tiny", 2)]));
    let told = run.quest().told.unwrap();
    assert_eq!(told.answer, "It says hello. That is all of it. There is no more.");
    run.end();
}

#[test]
fn it_speaks_last_a_right_is_doubted_and_what_was_overlooked_is_added_once() {
    let form = start("- item: The counter\n  - from: 1\n  - by: tiny\n  - done when: a.py is there");
    let back = "think [x]\nact [job.doubt(1.1, is it loud?), job.add(<<<\n- item: The border\n  - from: 1\n  - by: tiny\n  - done when: it is blue\n>>>)]";
    let run = Run::new("back", "Make a loud counter with a border.", &[&form, WRITE, DONE, TRY, RIGHT, back, TRY, RIGHT, WRITE, DONE, TRY, RIGHT, &reply("made: all [1.1].")]);
    assert_eq!(run.go(), Rest::Ended);
    let roles: Vec<String> = run.turns().into_iter().map(|(role, _)| role).collect();
    assert_eq!(roles, ["super-agent", "tiny", "tester", "super-agent", "tester", "tiny", "tester", "summary"]);
    let seen = run.said(&format!("{}.2", run.name));
    assert!(seen.contains("1. Make a loud counter with a border.") && seen.contains("Seen by tester: cat a.py gave it"), "{seen}");
    assert!(run.said(&format!("{}-1.1.3", run.name)).contains("Look at it first:\n- is it loud?"));
    run.end();
}

/// A model that helps nobody in this: what the testers said stands, and the signs' own answers are taken.
#[test]
fn without_an_answer_of_its_the_work_ends_all_the_same() {
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there");
    let look = "think [x]\nact [files.open(a.py)]";
    let run = Run::new("silent-lead", "Make a counter.", &[&form, WRITE, look, look, look, &reply("I would wait."), DONE, TRY, RIGHT]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.quest().nudges[0].by, crate::quest::By::Code);
    assert!(run.job().looked_back && matches!(run.job().items[0].state, State::Done { .. }));
    run.end();
}

#[test]
fn a_sign_wakes_it_with_the_fact_and_only_what_can_be_done_now() {
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there");
    let look = "think [x]\nact [files.open(a.py)]";
    let run = Run::new("woken", "Make a counter.", &[&form, WRITE, look, look, look, "think [x]\nact [job.nudge(You have seen a.py. Hand it in.)]", DONE, TRY, RIGHT, &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    let quest = run.quest();
    assert_eq!((quest.nudges[0].by, quest.nudges[0].did.as_str(), quest.nudges[0].helped), (crate::quest::By::SuperAgent, "it was told: You have seen a.py. Hand it in.", Some(true)));
    let woken = run.said(&format!("{}.2", run.name));
    assert!(woken.contains("The fact: files.open(a.py)") && woken.contains("If you decide nothing, this is done: it was told"), "{woken}");
    run.end();
}

#[test]
fn a_change_to_what_is_there_is_made_where_it_is() {
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there");
    let run = Run::new("goes-on-with", "Make a counter, a.py.", &[&form, WRITE, DONE, TRY, RIGHT, &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    let first = run.name.clone();
    let next = start(&format!("- in: {first}\n- item: It is louder\n  - by: tiny\n  - done when: a.py says so"));
    let unknown = start("- in: shop\n- item: It is louder\n  - by: tiny\n  - done when: a.py says so");
    let forgot = start("- item: It is louder\n  - by: tiny\n  - done when: a.py says so");
    let mut run = run.with(&[&unknown, &forgot, &next, "think [x]\nact [terminal.run(cat a.py)]", DONE, TRY, RIGHT, &reply("all is there")]);
    run.name = give(&run.files, "Make a.py louder.", &[]).unwrap().name;
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.quest().folder, Some(format!("quests/{first}")));
    let said = run.said(&format!("{}.1", run.name));
    assert!(said.contains(&format!("- {first}: \"Make a counter, a.py.\" It came to:")) && said.contains("there is no quest shop"), "{said}");
    assert!(said.contains(&format!("a.py was made in the quest {first}. To change that one, write the line `- in: {first}`")), "{said}");
    assert!(made_before("Make a.py louder.", &[run.quest()]).is_err() && made_before("Make b.py, e.g. for me@home.org", &[run.quest()]).is_ok());
    assert!(run.said(&format!("{}-1.1.1", run.name)).contains("one\n[exit 0]"), "the file of the first is there");
    run.end();
}

// ── What the person says while it goes on ────────────────────────────────

const NO_CENTS: &str = "No prices with cents.";

/// The run with one item, stopped as it is done and before the end: the person says something then.
fn done_and_then(test: &str, answers: &[&str]) -> Run {
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there\n- item: The border\n  - from: 1\n  - by: tiny\n  - done when: it is blue");
    let run = Run::new(test, "Make a counter with a border.", &[]);
    let run = run.with(&[&form, WRITE, DONE, TRY, RIGHT]);
    // The script ends here: the second item has no model, and waits for the person.
    assert_eq!(run.go(), Rest::NeedsYou);
    crate::quest::say(&run.files, &run.name, NO_CENTS).unwrap();
    Waiting::default().answer(&run.files, &run.name, 0, 0).unwrap();
    run.with(answers)
}

#[test]
fn what_is_done_already_is_tried_again_as_the_super_agent_says_and_it_is_told_who_has_the_words() {
    let doubt = "think [x]\nact [job.doubt(1.1, whether a price has cents)]";
    let run = done_and_then("hears", &[doubt, TRY, RIGHT, WRITE, DONE, TRY, RIGHT, &reply("all is there"), &reply("made: all [1.1].")]);
    assert_eq!(run.go(), Rest::Ended);
    let hears = run.quest().turns.iter().filter(|turn| turn.role == SUPER_AGENT).nth(1).unwrap().chat.clone();
    let said = run.said(&hears);
    assert!(said.contains(&format!("says this now, while the work goes on:\n2. {NO_CENTS}")) && said.contains("has these words already:\n- Item 1.2") && said.contains("Done before they said it:\n- Item 1.1"), "{said}");
    let job = run.job();
    assert_eq!((job.said[1].to.clone(), job.said[1].came.as_deref()), (vec![1], Some("1.1 is tried again: whether a price has cents")));
    run.end();
}

/// A model that wants an open item to have the words is right, and they are there: nothing is made for them.
#[test]
fn an_item_that_is_not_done_is_not_doubted_for_words_it_has() {
    let run = done_and_then("has-them", &["think [x]\nact [job.doubt(1.2, no cents)]", WRITE, DONE, TRY, RIGHT, &reply("all is there"), &reply("made: all [1.1].")]);
    assert_eq!(run.go(), Rest::Ended);
    let job = run.job();
    assert_eq!((job.items.len(), job.said[1].came.as_deref()), (2, Some("who has 1.2 has the words")));
    run.end();
}

#[test]
fn a_sentence_that_nobody_has_is_said_to_it_again_and_then_its_reason_stands() {
    // Everything is done as the words come: they are nobody's.
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there");
    let run = Run::new("nobody", "Make a counter.", &[&form, WRITE, DONE, TRY, RIGHT]);
    // (The look back has no answer, and the quest ends; so the words are put in before that, by hand.)
    let name = run.name.clone();
    pollster::block_on(run.hands.as_ref().unwrap().go(&name)).unwrap();
    crate::quest::change(&run.files, &name, |quest| {
        quest.ended = None;
        Ok(quest.told = None)
    })
    .unwrap();
    job::change(&run.files, &format!("{name}-1"), |job| {
        job.summary = None;
        job.hear("Thank you.", &crate::quest::now())
    })
    .unwrap();
    let run = run.with(&[&reply("ok"), &reply("It is thanks, and asks for nothing."), &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.job().said[1].came.as_deref(), Some("It is thanks, and asks for nothing."));
    let hears = run.quest().turns.iter().rfind(|turn| turn.role == SUPER_AGENT && turn.calls == 2).unwrap().chat.clone();
    assert!(run.said(&hears).contains("Nobody has this yet:\n- Thank you."));
    run.end();
}

#[test]
fn what_it_asks_about_the_words_waits_and_the_answer_is_put_to_who_is_not_done() {
    let ask = "think [x]\nact [quest.ask(Rounded how?, a price is a sum, <<<\n- Up: more\n- Down: less\n>>>)]";
    let run = done_and_then("hears-asks", &[ask, WRITE, DONE, TRY, RIGHT]);
    assert_eq!(run.go(), Rest::NeedsYou, "the second is done meanwhile");
    assert_eq!(run.job().unread(), [2]);
    Waiting::default().answer(&run.files, &run.name, 1, 1).unwrap();
    let run = run.with(&["think [x]\nact [job.doubt(1.1, a price is rounded down)]", TRY, RIGHT, &reply("all is there"), &reply("made: all [1.1].")]);
    assert_eq!(run.go(), Rest::Ended);
    let job = run.job();
    assert_eq!((job.said[2].words.as_str(), job.said[3].words.as_str()), ("Rounded how?", "Down"));
    assert_eq!(run.quest().questions.len(), 2, "it asks once");
    run.end();
}

#[test]
fn more_that_is_said_after_the_end_begins_a_job_in_the_same_folder() {
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there");
    let run = Run::new("after", "Make a counter.", &[&form, WRITE, DONE, TRY, RIGHT, &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    let folder = run.quest().folder();
    crate::quest::say(&run.files, &run.name, NO_CENTS).unwrap();
    let again = start("- item: Whole prices\n  - by: tiny\n  - done when: no price has cents");
    let run = run.with(&[&again, WRITE, DONE, TRY, RIGHT, &reply("all is there"), &reply("made: all [2.1].")]);
    assert_eq!(run.go(), Rest::Ended);
    let quest = run.quest();
    assert_eq!((quest.folder(), jobs(&run.files, &run.name).unwrap().len(), quest.unread()), (folder, 2, 0));
    let begins = quest.turns.iter().filter(|turn| turn.role == SUPER_AGENT).nth(2).unwrap().chat.clone();
    let said = run.said(&begins);
    assert!(said.contains("They wanted: Make a counter.") && said.contains(&format!("1. {NO_CENTS}")) && !said.contains("2. "), "{said}");
    run.end();
}

/// It makes who works, guides and judges. Whatever it asks for besides is not there, at any moment.
#[test]
fn it_has_only_its_own_calls_at_every_moment() {
    let form = start("- item: The counter\n  - by: tiny\n  - done when: a.py is there");
    let grab = "think [x]\nact [files.write(a.py, x), files.open(a.py), terminal.run(ls), theme.list(), preview.open(a), web.read(a), job.right(1.1, x)]";
    let look = "think [x]\nact [files.open(a.py)]";
    // At the start, at a sign, and as it looks back.
    let run = Run::new("only-its-own", "Make a counter.", &[grab, &form, WRITE, look, look, look, grab, "think [x]\nact [job.nudge(Hand it in.)]", DONE, TRY, RIGHT, grab, &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    // And as the person says more.
    job::change(&run.files, &run.job().name, |job| {
        job.summary = None;
        job.hear(NO_CENTS, &crate::quest::now())
    })
    .unwrap();
    crate::quest::change(&run.files, &run.name, |quest| Ok(quest.ended = None)).unwrap();
    let run = run.with(&[grab, &reply("It has no price."), &reply("It has no price."), &reply("all is there")]);
    assert_eq!(run.go(), Rest::Ended);
    let chats: Vec<String> = run.quest().turns.iter().filter(|turn| turn.role == SUPER_AGENT).take(4).map(|turn| turn.chat.clone()).collect();
    assert_eq!(chats.len(), 4);
    for chat in chats {
        let said = run.said(&chat);
        for tool in ["files.write", "files.open", "terminal.run", "theme.list", "preview.open", "web.read", "job.right"] {
            assert!(said.contains(&format!("error: no tool named {tool}")), "{chat} has {tool}: {said}");
        }
    }
    run.end();
}

#[test]
fn words_said_as_it_answers_are_not_lost_with_the_end() {
    let mut run = Run::new("as-it-answers", "What is a palindrome?", &[]);
    let script = Arc::new(Scripted::new([reply("It reads the same both ways."), reply("Anna is one.")]));
    let (files, name, first) = (run.files.clone(), run.name.clone(), std::sync::Once::new());
    let hands = Hands { lead: None, ..run.hands.take().unwrap() };
    let asking: crate::quest::work::Asking = Arc::new(move |_, _| {
        first.call_once(|| crate::quest::say(&files, &name, "Name one.").unwrap());
        script.clone()
    });
    run.hands = Some(Hands { asking, ..hands }.led());
    assert_eq!(run.go(), Rest::Ended);
    let quest = run.quest();
    assert_eq!((quest.turns.len(), quest.told.as_ref().unwrap().answer.as_str(), quest.unread()), (2, "Anna is one.", 0));
    assert!(run.said(&format!("{}.2", run.name)).contains("1. What is a palindrome?\n2. Name one."));
    run.end();
}
