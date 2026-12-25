//! Made-up runs: each answer of a model is written here, and a stand-in does the work on this Mac.

use std::cell::Cell;

use engine::Scripted;

use super::*;
use crate::building::tools;
use crate::quest::depth::markdown;
use crate::quest::moment::Does as Doing;
use crate::quest::{give, tallies};
use crate::stand_in::StandIn;
use crate::tests::store;
use crate::{Choice, Settings, Themes};

/// A quest with its hands. `answers`: of each model by name, in order.
pub struct Run {
    pub machine: StandIn,
    pub hands: Option<Hands>,
    pub files: Arc<dyn Store>,
    pub name: String,
    asked: Arc<Mutex<Vec<String>>>,
    paused: Rc<Cell<u32>>,
}

const WORDS: &str = "Make a counter. Make it loud.";
const TRY: &str = "think [x]\nact [terminal.run(cat a.py)]";
const RIGHT: &str = "think [x]\nact [reply(right: cat a.py gave it)]";
const WRITE: &str = "think [x]\nact [files.write(a.py, one)]";
const DONE: &str = "think [x]\nact [reply(wrote a.py)]";
const LOOK: &str = "think [x]\nact [files.open(a.py)]";

fn item(what: &str, from: usize, needs: &[usize]) -> Item {
    Item::new(what, &[from], "tiny", needs, "a.py is there")
}

/// The two items most runs have: the second needs the first.
fn two() -> Vec<Item> {
    vec![item("The counter", 1, &[]), item("Loud", 2, &[1])]
}

impl Run {
    pub fn new(test: &str, items: Vec<Item>, models: &[(&str, &[&str])]) -> Run {
        let (files, machine) = (store(), StandIn::new(test));
        // A builder without phases: a plan would hold back its first reply.
        files.write(crate::roles::KIND, "tiny", &crate::values(&[("description", "Builds"), ("tools", "files, terminal"), ("instructions", "Build.")])).unwrap();
        let name = give(&files, WORDS, &["delete anything".into()]).unwrap().name;
        let toolbox = tools(&machine);
        let no_work: Vec<(usize, job::NoItem)> = (1..=2).filter(|n| !items.iter().any(|item| item.from.contains(n))).map(|n| (n, job::NoItem::Because("not now".to_string()))).collect();
        job::start(&files, &name, WORDS, items, &no_work, &roles(&files, &toolbox)).unwrap();
        let of = |name: &str| Settings { base: "http://127.0.0.1:1/v1".into(), model: name.into(), ..Settings::default() };
        let others = models[1..].iter().map(|(name, _)| Choice { name: name.to_string(), settings: of(name), may_be_picked: *name != "closed", why_not: None }).collect();
        let choices = Choices { app: of(models[0].0), name: models[0].0.into(), others };
        let scripts: BTreeMap<String, Arc<Scripted>> = models.iter().map(|(name, answers)| (name.to_string(), Arc::new(Scripted::new(answers.iter().copied())))).collect();
        let (asked, paused) = (Arc::new(Mutex::new(Vec::new())), Rc::new(Cell::new(0)));
        let (heard, waits) = (asked.clone(), paused.clone());
        let asking: Asking = Arc::new(move |chosen, _| {
            heard.lock().unwrap().push(chosen.name.clone());
            scripts[&chosen.name].clone()
        });
        let pause: Pause = Arc::new(move || {
            waits.set(waits.get() + 1);
            Box::pin(async {})
        });
        let hands = Hands { asking, desk: machine.desk.clone(), ..Hands::new(files.clone(), toolbox, choices, pause) };
        Run { machine, hands: Some(hands), files, name, asked, paused }
    }

    fn led(mut self, lead: Arc<dyn Lead>) -> Run {
        self.hands.as_mut().unwrap().lead = Some(lead);
        self
    }

    pub fn go(&self) -> Rest {
        pollster::block_on(self.hands.as_ref().unwrap().go(&self.name)).unwrap()
    }

    pub fn job(&self) -> Job {
        crate::quest::jobs(&self.files, &self.name).unwrap().remove(0)
    }

    pub fn quest(&self) -> Quest {
        quest(&self.files, &self.name).unwrap()
    }

    /// (sign, whether it helped) of each nudge.
    fn nudges(&self) -> Vec<(Sign, Option<bool>)> {
        self.quest().nudges.iter().map(|nudge| (nudge.sign, nudge.helped)).collect()
    }

    pub fn said(&self, turn: usize) -> String {
        self.files.messages(&self.quest().turns[turn].chat).unwrap().into_iter().map(|message| format!("{}: {}\n", message.role.word(), message.words)).collect()
    }

    pub fn end(mut self) {
        self.hands = None; // it holds the desk
        self.machine.end();
    }
}

/// A super agent that says this each time, and keeps what it was woken with.
struct Says(Does, Mutex<Vec<Off>>);

impl Says {
    fn new(does: Does) -> Arc<Says> {
        Arc::new(Says(does, Mutex::default()))
    }
}

impl Lead for Says {
    fn decide<'a>(&'a self, off: &'a Off) -> Asked<'a, Result<Does, Error>> {
        self.1.lock().unwrap().push(off.clone());
        Box::pin(async { Ok(self.0.clone()) })
    }
}

#[test]
fn a_run_that_goes_well_wakes_nobody_and_is_told_with_what_was_seen() {
    let summary = "think [x]\nact [reply(<<<\nnutshell: The counter is there [1.1]. All love it.\nmade: a.py [1.1].\n>>>)]";
    let run = Run::new("well", two(), &[("app", &[WRITE, DONE, TRY, RIGHT, WRITE, DONE, TRY, RIGHT, summary])]);
    let lead = Says::new(Does::NewMember);
    let run = run.led(lead.clone());
    assert_eq!(run.go(), Rest::Ended);
    assert!(lead.1.lock().unwrap().is_empty() && run.nudges().is_empty());
    let (job, quest) = (run.job(), run.quest());
    let told = quest.told.clone().unwrap();
    assert_eq!((told.nutshell.as_str(), told.taken_out.len()), ("The counter is there [1.1].", 1));
    assert_eq!(job.summary.as_ref(), Some(&told.nutshell));
    assert!(quest.ended.is_some());
    let turns: Vec<(&str, usize, bool, &str, u32)> = quest.turns.iter().map(|turn| (turn.chat.as_str(), turn.item, turn.is_trying, turn.role.as_str(), turn.calls)).collect();
    assert_eq!(turns, [("make-a-counter-make-it-1.1.1", 1, false, "tiny", 2), ("make-a-counter-make-it-1.1.2", 1, true, "tester", 2), ("make-a-counter-make-it-1.2.1", 2, false, "tiny", 2), ("make-a-counter-make-it-1.2.2", 2, true, "tester", 2), ("make-a-counter-make-it-1.0.1", 0, false, "summary", 1)]);
    // One folder for all of them, and none of them on the Chat page.
    assert!(run.machine.folder("quests/make-a-counter-make-it/a.py").exists());
    assert_eq!(crate::agents(&run.files), ["builder", "chat", "lead"]);
    // Each is told its task, the person's words, what must not happen and what it builds on.
    let task = run.said(2);
    for part in ["Do this one thing: Loud", "- Make it loud.", "It is done when: a.py is there", "- delete anything", "- The counter: cat a.py gave it"] {
        assert!(task.contains(part), "{part}: {task}");
    }
    assert_eq!(tallies(&run.files)["app"].by_role["tiny"], (2, 2));
    run.end();
}

#[test]
fn the_same_result_again_is_nudged_with_the_fact_and_the_nudge_is_in_the_next_prompt() {
    let run = Run::new("same", vec![item("The counter", 1, &[])], &[("app", &[WRITE, LOOK, LOOK, LOOK, DONE, TRY, RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.nudges(), [(Sign::SameResult, Some(true))]);
    let nudge = run.quest().nudges.remove(0);
    assert_eq!(nudge.by, By::Code);
    assert!(nudge.fact.contains("files.open(a.py)") && nudge.did.contains("What do you believe now"), "{nudge:?}");
    let said = run.said(0);
    let (nudged, done) = (said.find("engine: files.open(a.py)").unwrap(), said.find("reply(wrote a.py)").unwrap());
    assert!(nudged < done, "{said}");
    run.end();
}

/// Nudged, then by another model, then given up: no number of steps is needed for that to end.
#[test]
fn a_circle_goes_to_another_model_and_then_ends_and_what_does_not_need_it_goes_on() {
    let circle = [LOOK, LOOK, LOOK, LOOK, LOOK, LOOK];
    let other = [LOOK, LOOK, LOOK];
    let items = vec![item("The counter", 1, &[]), item("Loud", 2, &[])];
    let app: Vec<&str> = circle.into_iter().chain([WRITE, DONE, TRY, RIGHT, "think [x]\nact [reply(nutshell: all well [1.1].)]"]).collect();
    let run = Run::new("circle", items, &[("app", &app), ("closed", &[]), ("far", &other)]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.nudges(), [(Sign::SameResult, Some(false)), (Sign::SameResult, Some(false)), (Sign::SameResult, None)]);
    assert_eq!(*run.asked.lock().unwrap(), ["app", "far", "app", "app", "app"], "never one the person has not allowed");
    let quest = run.quest();
    assert!(quest.turns[1].why.contains("gave the same 3 times"), "{:?}", quest.turns[1]);
    assert!(run.said(1).contains("Another model began this and could not go on. Nothing was changed yet."));
    let job = run.job();
    assert!(matches!(&job.items[0].state, State::Stuck { why } if why.contains("gave the same 3 times")));
    assert!(matches!(job.items[1].state, State::Done { .. }));
    // The model said that all is well.
    assert_eq!(quest.told.unwrap().nutshell, "Of 2 items: 1 stuck. all well [1.1]. (1.1 is not done.)");
    run.end();
}

#[test]
fn an_error_two_mends_did_not_mend_is_nudged_back_to_the_design() {
    let bad = |text: &str| format!("think [x]\nact [files.write(a.py, {text}), terminal.run(python3 a.py)]");
    let (one, two, three) = (bad("import nope1x"), bad("import nope1x as b"), bad("import nope1x as c"));
    let run = Run::new("error", vec![item("The counter", 1, &[])], &[("app", &[&one, &two, &three, WRITE, DONE, TRY, RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.nudges(), [(Sign::SameError, Some(true))]);
    let nudge = run.quest().nudges.remove(0);
    assert!(nudge.fact.contains("No module named 'nope1x'") && nudge.did.contains("go back to the design"), "{nudge:?}");
    run.end();
}

#[test]
fn a_file_the_item_is_not_about_is_nudged_with_the_items_own_files() {
    let other = "think [x]\nact [files.write(b.py, one)]";
    let items = vec![Item { files: vec!["a.py".into()], ..item("The counter", 1, &[]) }];
    let run = Run::new("outside", items, &[("app", &[other, WRITE, DONE, TRY, RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.nudges(), [(Sign::Outside, Some(true))]);
    assert!(run.said(0).contains("engine: b.py was changed, and this item is about a.py."));
    run.end();
}

#[test]
fn a_right_that_no_tool_showed_goes_back_to_the_tester() {
    let run = Run::new("claim", vec![item("The counter", 1, &[])], &[("app", &[DONE, RIGHT, "think [x]\nact [terminal.run(ls)]", RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.nudges(), [(Sign::OnlySaid, Some(true))]);
    let tester = run.said(1);
    assert!(tester.contains("(No tool showed any of that: it is only said.)"), "{tester}");
    assert!(tester.contains("person: It says that it is right"), "{tester}");
    assert!(matches!(&run.job().items[0].state, State::Done { showed, .. } if showed[0].starts_with("terminal.run(ls)")));
    run.end();
}

#[test]
fn a_tester_that_never_looks_leaves_the_item_untried_and_never_right() {
    let run = Run::new("never", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, RIGHT, RIGHT])]);
    run.go();
    assert!(matches!(&run.job().items[0].state, State::NotTried { why, .. } if why.contains("no tool showed it")), "{:?}", run.job().items[0].state);
    assert!(run.quest().told.unwrap().nutshell.contains("1 made but not tried"));
    run.end();
}

#[test]
fn many_steps_split_the_item_when_the_super_agent_says_so_and_its_parts_are_done() {
    let looks: Vec<String> = (0..40).map(|n| format!("think [x]\nact [files.open({n}.py)]")).collect();
    let part = |what: &str| Item::new(what, &[1], "tiny", &[], "a.py is there");
    let lead = Says::new(Does::Split { parts: vec![part("The file"), part("The number")], why: "too large".into() });
    let good = [WRITE, DONE, TRY, RIGHT];
    let answers: Vec<&str> = looks.iter().map(String::as_str).chain(good).chain(good).chain(["think [x]\nact [reply(made: a.py [1.2].)]"]).collect();
    let run = Run::new("split", vec![item("The counter", 1, &[])], &[("app", &answers)]).led(lead.clone());
    assert_eq!(run.go(), Rest::Ended);
    let woken = lead.1.lock().unwrap().clone();
    assert_eq!((woken.len(), woken[0].sign, woken[0].around.len()), (1, Sign::NothingMoves, 6), "woken once, with the lines around it");
    assert_eq!(run.quest().nudges[0].by, By::SuperAgent);
    let job = run.job();
    assert_eq!((job.items.len(), job.items[0].parts(), job.is_closed(1)), (3, &[2, 3][..], true));
    run.end();
}

#[test]
fn a_long_item_is_looked_at_again_and_again_and_never_ended_for_its_length() {
    let looks: Vec<String> = (0..165).map(|n| format!("think [x]\nact [files.open({n}.py)]")).collect();
    let answers: Vec<&str> = looks.iter().map(String::as_str).chain([DONE, "think [x]\nact [terminal.run(ls)]", RIGHT]).collect();
    let run = Run::new("long", vec![item("The counter", 1, &[])], &[("app", &answers)]);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!((run.nudges(), run.quest().turns[0].calls), (vec![(Sign::NothingMoves, Some(false)), (Sign::NothingMoves, Some(false)), (Sign::NothingMoves, Some(false)), (Sign::NothingMoves, Some(true))], 166));
    run.end();
}

/// A model during whose fifth answer the person changes `cycles/quest.md`.
struct Changes {
    files: Arc<dyn Store>,
    script: Scripted,
}

impl Inference for Changes {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a engine::Picture>) -> Asked<'a, Result<String, Error>> {
        if self.script.saw.lock().unwrap().len() == 4 {
            self.files.write(engine::cycle::KIND, "quest", &crate::values(&[("many", "10"), ("nudge-nothing-moves", "Hand in what there is.")])).unwrap();
        }
        self.script.ask(prompt, picture)
    }
    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

#[test]
fn a_number_and_a_sentence_of_the_watching_count_from_the_next_look_on() {
    let looks: Vec<String> = (0..12).map(|n| format!("think [x]\nact [files.open({n}.py)]")).collect();
    let answers = looks.iter().map(String::as_str).chain([DONE, "think [x]\nact [terminal.run(ls)]", RIGHT]);
    let mut run = Run::new("changed", vec![item("The counter", 1, &[])], &[("app", &[])]);
    let model = Arc::new(Changes { files: run.files.clone(), script: Scripted::new(answers) });
    run.hands.as_mut().unwrap().asking = Arc::new(move |_, _| model.clone());
    assert_eq!(run.go(), Rest::Ended);
    let nudges = run.quest().nudges;
    assert_eq!((nudges.len(), nudges[0].did.as_str()), (1, "it was told: 10 calls were made, and nothing was handed in or ended by them. Hand in what there is."));
    run.end();
}

#[test]
fn a_super_agent_that_says_what_cannot_be_done_or_the_same_for_ever_is_not_followed() {
    let cannot = [Does::Model(Pick { model: "closed".into(), why: "famous".into() }), Does::Role { role: "wizard".into(), why: "x".into() }, Does::Split { parts: vec![item("One", 1, &[])], why: "x".into() }, Does::Nudge("Go on.".into())];
    for (at, does) in cannot.into_iter().enumerate() {
        let is_nudge = matches!(does, Does::Nudge(_));
        let run = Run::new(&format!("cannot{at}"), vec![item("The counter", 1, &[])], &[("app", &[LOOK; 60]), ("closed", &[])]).led(Says::new(does));
        run.go();
        assert!(matches!(run.job().items[0].state, State::Stuck { .. }));
        let quest = run.quest();
        assert_eq!((quest.nudges.len(), quest.nudges[0].by == By::SuperAgent), (2, is_nudge), "{at}");
        assert!(!run.asked.lock().unwrap().contains(&"closed".to_string()));
        run.end();
    }
}

#[test]
fn a_full_prompt_gives_the_item_to_someone_new_with_only_what_there_is() {
    let run = Run::new("full", vec![item("The counter", 1, &[])], &[("app", &[WRITE, WRITE, DONE, TRY, RIGHT])]);
    // What was summed up before the second prompt is put there by hand: a small model's window would do it.
    let (files, chat) = (run.files.clone(), "make-a-counter-make-it-1.1.1");
    for n in [1, 2] {
        files.append(chat, &[Message::now(Said::Summary, format!("In place of the first {n} messages: work"))]).unwrap();
    }
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.nudges(), [(Sign::Full, Some(true))]);
    assert_eq!(run.quest().turns[1].chat, "make-a-counter-make-it-1.1.2");
    let new = run.said(1);
    assert!(new.contains("Another began this, and you go on with it.") && !new.contains("In place of"), "{new}");
    run.end();
}

#[test]
fn a_model_without_an_answer_is_asked_again_then_another_and_then_the_person() {
    // `app` has no answers at all; `far` only for the second round.
    let run = Run::new("silent", vec![item("The counter", 1, &[])], &[("app", &[]), ("far", &[])]);
    assert_eq!(run.go(), Rest::NeedsYou);
    assert_eq!((run.paused.get(), run.asked.lock().unwrap().clone()), (1, vec!["app".to_string(), "far".to_string()]));
    assert_eq!(run.nudges().iter().map(|(sign, _)| *sign).collect::<Vec<_>>(), [Sign::NoAnswer; 3]);
    let (name, n, question) = asks::needs_you(&run.files).remove(0);
    assert!(question.why.contains("the script has no answers left") && question.meanwhile.is_none(), "{question:?}");
    assert_eq!(run.go(), Rest::NeedsYou, "nothing is asked while it waits");
    assert_eq!(run.asked.lock().unwrap().len(), 2);
    asks::Waiting::default().answer(&run.files, &name, n, 0).unwrap();
    assert_eq!(run.go(), Rest::NeedsYou, "begun anew, with every way open again");
    assert_eq!(run.nudges().len(), 5, "asked again, and then the person: no model is left that did not try");
    asks::Waiting::default().answer(&run.files, &name, 1, 1).unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.quest().told.unwrap().nutshell, "Of 1 items: 1 stuck.");
    run.end();
}

#[test]
fn what_was_made_and_could_not_be_tried_waits_for_the_person_and_is_kept() {
    let run = Run::new("untried", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, "think [x]\nact [reply(looks nice)]"])]);
    assert_eq!(run.go(), Rest::NeedsYou);
    assert!(matches!(run.job().items[0].state, State::ToBeTried { .. }));
    assert_eq!((run.go(), run.quest().turns.len()), (Rest::NeedsYou, 2));
    asks::Waiting::default().answer(&run.files, &run.name, 0, 1).unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert!(matches!(run.job().items[0].state, State::NotTried { .. }));
    run.end();
}

#[test]
fn a_fault_goes_back_to_who_made_it_to_the_letter() {
    let wrong = "think [x]\nact [reply(**Wrong:** it says one, not two)]";
    let run = Run::new("fault", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, wrong, WRITE, DONE, TRY, RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    assert!(run.said(2).contains("Told by who tried it, or began it, before you:\n- it says one, not two"), "{}", run.said(2));
    assert_eq!(tallies(&run.files)["app"].by_role["tiny"], (1, 0), "not at the first try");
    run.end();
}

#[test]
fn one_small_item_is_closed_by_its_tools_own_answer_without_a_tester_or_a_summary() {
    let dark = Item::new("Dark", &[1], "app", &[], "the dark one is shown");
    let mut run = Run::new("small", vec![dark], &[("app", &["think [x]\nact [theme.apply(Night)]", "think [x]\nact [reply(It is dark now.)]"])]);
    let themes = Arc::new(Mutex::new(Themes::of(vec![("Night".into(), vec!["dark".into()])])));
    run.hands.as_mut().unwrap().toolbox = crate::toolbox(themes, &run.machine.desk);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!((run.quest().turns.len(), run.quest().told.unwrap().nutshell.as_str()), (1, "It is dark now [1.1]."));
    run.end();
}

/// One that is kept to the sandbox is there in a quest too, and who tries what it made looks there.
#[test]
fn who_tries_what_was_made_in_the_sandbox_looks_there() {
    let run = Run::new("place", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    run.files.write(crate::roles::KIND, "tiny", &crate::values(&[("description", "Builds"), ("tools", "files, terminal"), ("place", "sandbox"), ("instructions", "Build.")])).unwrap();
    let computer = crate::machine::Known { home: "/Users/pat/dry".into(), tilde: "/Users/pat".into(), has: "on the person's own computer.".into() };
    run.machine.desk.works_in(crate::machine::Machines { chosen: crate::Machine::Computer, computer: Ok(computer), ..Default::default() });
    // (Only the sandbox stands in here: a command on the computer would be refused.)
    assert_eq!(run.go(), Rest::Ended);
    assert!(matches!(run.job().items[0].state, State::Done { .. }), "{:?}", run.job().items[0].state);
    run.end();
}

#[test]
fn what_a_tester_did_is_tried_by_another_role() {
    let run = Run::new("other", vec![Item::new("The counter", &[1], "tester", &[], "it was looked at")], &[("app", &[TRY, DONE, "think [x]\nact [theme.list()]", RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    let roles: Vec<String> = run.quest().turns.into_iter().map(|turn| turn.role).collect();
    assert_eq!((roles[0].as_str(), roles.len(), roles[1] != "tester"), ("tester", 2, true));
    run.end();
}

#[test]
fn a_stop_ends_it_and_what_was_at_work_begins_again() {
    let mut run = Run::new("stop", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    // It comes as the first who works begins.
    let hands = run.hands.as_mut().unwrap();
    let (asking, stop) = (hands.asking.clone(), hands.stop.clone());
    hands.asking = Arc::new(move |chosen, stand| {
        stop.now();
        asking(chosen, stand)
    });
    assert_eq!(run.go(), Rest::Stopped);
    let (job, quest) = (run.job(), run.quest());
    assert!(job.is_stopped && matches!(job.items[0].state, State::Open), "{:?}", job.items[0].state);
    assert_eq!((quest.turns.len(), quest.turns[0].came.as_str()), (1, "stopped by the person"));
    crate::quest::stop(&run.files, &run.name, "").unwrap();
    assert_eq!((run.go(), run.quest().turns.len()), (Rest::Stopped, 1), "until the person lets it go on");
    crate::quest::go_on(&run.files, &run.name).unwrap();
    let hands = run.hands.as_mut().unwrap();
    hands.stop = Stop::default();
    let script = Arc::new(Scripted::new([WRITE, DONE, TRY, RIGHT]));
    hands.asking = Arc::new(move |_, _| script.clone());
    assert_eq!(run.go(), Rest::Ended);
    let turns: Vec<(usize, bool)> = run.quest().turns.iter().map(|turn| (turn.item, turn.is_trying)).collect();
    assert_eq!(turns, [(1, false), (1, false), (1, true)], "the item is begun anew");
    run.end();
}

/// The person pressed Stop and at once Go on: the quest was let go on before its job had stopped.
#[test]
fn a_quest_that_was_let_go_on_while_its_stop_took_effect_goes_on() {
    let run = Run::new("stop-go", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    job::change(&run.files, &run.job().name, Job::stop).unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert!(!run.job().is_stopped);
    run.end();
}

/// A super agent that looks back like this, and counts how often.
struct LooksBack<T: Fn() -> Result<(), Error>>(T, Cell<u32>);

impl<T: Fn() -> Result<(), Error>> Lead for LooksBack<T> {
    fn look_back<'a>(&'a self, _: &'a Job) -> Asked<'a, Result<(), Error>> {
        self.1.set(self.1.get() + 1);
        let came = self.0();
        Box::pin(async { came })
    }

    fn decide<'a>(&'a self, _: &'a Off) -> Asked<'a, Result<Does, Error>> {
        Box::pin(async { Err(Error::Model("nothing".into())) })
    }
}

#[test]
fn a_stop_during_the_last_look_is_a_stop_and_the_look_is_made_when_it_goes_on() {
    let mut run = Run::new("stop-back", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    let stop = run.hands.as_ref().unwrap().stop.clone();
    run = run.led(Arc::new(LooksBack(move || { stop.now(); Err(Error::ByPerson) }, Cell::new(0))));
    assert_eq!(run.go(), Rest::Stopped);
    assert!(run.job().is_stopped && !run.job().looked_back && run.quest().ended.is_none());
    let looks = Arc::new(LooksBack(|| Ok(()), Cell::new(0)));
    run = run.led(looks.clone());
    run.hands.as_mut().unwrap().stop = Stop::default();
    assert_eq!((run.go(), looks.1.get()), (Rest::Ended, 1));
    assert!(run.job().looked_back && !run.quest().told.unwrap().open.contains("Nobody held"));
    run.end();
}

#[test]
fn a_stop_while_the_summary_is_written_is_a_stop_too() {
    let mut run = Run::new("stop-summary", two(), &[("app", &[WRITE, DONE, TRY, RIGHT, WRITE, DONE, TRY, RIGHT])]);
    let hands = run.hands.as_mut().unwrap();
    let (asking, stop, turns) = (hands.asking.clone(), hands.stop.clone(), Cell::new(0));
    hands.asking = Arc::new(move |chosen, stand| {
        turns.set(turns.get() + 1);
        if turns.get() == 5 {
            stop.now();
        }
        asking(chosen, stand)
    });
    assert_eq!(run.go(), Rest::Stopped);
    assert!(run.job().is_stopped && run.quest().told.is_none());
    let hands = run.hands.as_mut().unwrap();
    hands.stop = Stop::default();
    hands.asking = Arc::new(|_, _| Arc::new(Scripted::new(["think [x]\nact [reply(nutshell: The counter is there [1.1].)]"])));
    assert_eq!(run.go(), Rest::Ended);
    let quest = run.quest();
    assert_eq!((quest.told.unwrap().nutshell.as_str(), quest.turns[5].chat.as_str()), ("The counter is there [1.1].", "make-a-counter-make-it-1.0.2"));
    run.end();
}

#[test]
fn a_last_look_without_an_answer_is_made_once_more_and_then_the_person_is_told() {
    let run = Run::new("no-back", vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    let looks = Arc::new(LooksBack(|| Err(Error::Model("no model is there".into())), Cell::new(0)));
    let run = run.led(looks.clone());
    assert_eq!((run.go(), looks.1.get(), run.paused.get()), (Rest::Ended, 2, 1));
    let open = run.quest().told.unwrap().open;
    assert!(open.contains("Nobody held it against all that you said: no model is there"), "{open}");
    run.end();
}

/// A super agent that takes apart whatever goes in circles: the parts of a circle are not taken apart again.
#[test]
fn a_part_that_goes_in_circles_too_is_not_split_again() {
    let part = |what: &str| Item::new(what, &[1], "tiny", &[], "a.py is there");
    let lead = Says::new(Does::Split { parts: vec![part("The file"), part("The number")], why: "too large".into() });
    let run = Run::new("splits", vec![item("The counter", 1, &[])], &[("app", &[LOOK; 60])]).led(lead);
    assert_eq!(run.go(), Rest::Ended);
    let job = run.job();
    assert_eq!(job.items.len(), 3);
    assert!(job.items[1..].iter().all(|item| matches!(item.state, State::Stuck { .. })));
    run.end();
}

#[test]
fn two_do_not_work_on_one_quest_at_once() {
    let run = Run::new("twice", two(), &[("app", &[])]);
    let first = Only::one(&run.files, &run.name).unwrap();
    let refused = pollster::block_on(run.hands.as_ref().unwrap().go(&run.name)).unwrap_err();
    assert!(refused.to_string().contains("somebody works on this quest already") && run.quest().turns.is_empty());
    drop(first);
    assert!(Only::one(&run.files, &run.name).is_ok());
    run.end();
}

#[test]
fn the_role_the_person_pinned_goes_before_the_pick_and_no_other_model_takes_over() {
    let picked = Item { model: Some(Pick { model: "far".into(), why: "reads more".into() }), ..item("The counter", 1, &[]) };
    let run = Run::new("pick", vec![picked.clone()], &[("app", &[TRY, RIGHT]), ("far", &[WRITE, DONE])]);
    assert_eq!(run.go(), Rest::Ended);
    let models: Vec<(String, String)> = run.quest().turns.into_iter().map(|turn| (turn.model, turn.why)).collect();
    assert_eq!(models, [("far".to_string(), "reads more".to_string()), ("app".to_string(), "the app's one model".to_string())]);
    run.end();
    let run = Run::new("pinned", vec![picked], &[("app", &[]), ("far", &[]), ("mine", &[])]);
    run.files.write(crate::roles::KIND, "tiny", &crate::values(&[("description", "Builds"), ("tools", "files, terminal"), ("model", "mine"), ("instructions", "Build.")])).unwrap();
    assert_eq!(run.go(), Rest::NeedsYou);
    assert_eq!(*run.asked.lock().unwrap(), ["mine"]);
    run.end();
}

/// The whole way with the model on this machine: `cargo test -p chat real_model -- --ignored --nocapture`.
#[test]
#[ignore = "asks the model on this machine, for minutes"]
fn a_quest_with_the_real_model() {
    let words = "Make a Python script count.py that prints how many words the file named on its command line has. With no name it says how to use it, and exits with 2.";
    let (files, machine) = (store(), StandIn::new("real"));
    let name = give(&files, words, &[]).unwrap().name;
    let toolbox = tools(&machine);
    let items = vec![
        Item { files: vec!["count.py".into()], ..Item::new("count.py prints how many words a file has", &[1], "builder", &[], "for a file of three words it prints 3") },
        Item { files: vec!["count.py".into()], ..Item::new("Without a name it says how to use it", &[2], "builder", &[1], "it prints how to use it and exits with 2") },
    ];
    job::start(&files, &name, words, items, &[], &roles(&files, &toolbox)).unwrap();
    let app = Settings { base: "http://127.0.0.1:8873/v1".into(), model: "Muse-Glimmer-1.5-30B-oQ4e-q4q8".into(), reasoning: "low".into(), temperature: "0.2".into(), ..Settings::default() };
    let pause: Pause = Arc::new(|| Box::pin(async { std::thread::sleep(std::time::Duration::from_secs(5)) }));
    let hands = Hands::new(files.clone(), toolbox, Choices::only(app), pause);
    let rest = pollster::block_on(hands.go(&name)).unwrap();
    let record = Record::read(&files, &name).unwrap();
    println!("{rest:?}\n\n{}\n\n----\n\n{}", markdown(&record.dive()), markdown(&record.deep_dive()));
    drop(hands);
    machine.end();
}

#[test]
fn a_verdict_is_read_as_testers_write_it() {
    let read = |reply: &str| verdict(reply);
    assert_eq!(read("right: it ran"), Some((Verdict::Right, "it ran".into())));
    assert_eq!(read("- **Wrong**: no"), Some((Verdict::Wrong, "no".into())));
    assert_eq!(read("Cannot be tried: no screen"), Some((Verdict::CannotBeTried, "no screen".into())));
    for none in ["It is right: yes", "rightly so", "", "right", "écrit: x"] {
        assert_eq!(read(none), None, "{none}");
    }
}

/// A model whose server answers one at a time, and takes a while for each.
struct InLine {
    model: Arc<dyn Inference>,
    stand: Stand,
    /// How many it answers now, and the most it ever did.
    at_once: Arc<Mutex<(usize, usize)>>,
}

impl Inference for InLine {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a engine::Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move {
            let _turn = self.stand.turn("http://127.0.0.1:4101/v1").await;
            {
                let mut now = self.at_once.lock().unwrap();
                *now = (now.0 + 1, now.1.max(now.0 + 1));
            }
            let began = std::time::Instant::now();
            std::future::poll_fn(|cx| {
                cx.waker().wake_by_ref();
                if began.elapsed().as_millis() > 30 { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
            })
            .await;
            self.at_once.lock().unwrap().0 -= 1;
            self.model.ask(prompt, picture).await
        })
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

/// Two quests at one server: one is answered, the other says that it waits, and nothing is off by that.
#[test]
fn two_quests_are_answered_in_turn_and_the_one_that_waits_says_so() {
    let run = |test: &str| Run::new(test, vec![item("The counter", 1, &[])], &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    let (mut one, mut other) = (run("line-one"), run("line-two"));
    crate::quest::give(&other.files, "Another", &[]).unwrap();
    let (at_once, moments) = (Arc::<Mutex<(usize, usize)>>::default(), [Moments::default(), Moments::default()]);
    for (run, moments) in [&mut one, &mut other].into_iter().zip(&moments) {
        let hands = run.hands.as_mut().unwrap();
        let (asking, at_once) = (hands.asking.clone(), at_once.clone());
        hands.moments = moments.clone();
        hands.asking = Arc::new(move |chosen, stand| Arc::new(InLine { model: asking(chosen, Stand::default()), stand, at_once: at_once.clone() }));
    }
    let mut seen: Vec<[Option<Doing>; 2]> = Vec::new();
    let (mut first, mut second) = (Box::pin(one.hands.as_ref().unwrap().go(&one.name)), Box::pin(other.hands.as_ref().unwrap().go(&other.name)));
    let mut ended = [false, false];
    pollster::block_on(std::future::poll_fn(|cx| {
        ended[0] = ended[0] || first.as_mut().poll(cx).is_ready();
        ended[1] = ended[1] || second.as_mut().poll(cx).is_ready();
        seen.push([&moments[0], &moments[1]].map(|moments| moments.all().into_values().next().and_then(|quest| quest.at.into_values().next()).map(|moment| moment.does)));
        if ended == [true, true] { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
    }));
    drop((first, second));
    assert_eq!(at_once.lock().unwrap().1, 1);
    let waits = [Some(Doing::IsAnswered), Some(Doing::WaitsForModel)];
    assert!(seen.iter().any(|now| *now == waits || [now[1].clone(), now[0].clone()] == waits), "{seen:?}");
    assert!(!seen.contains(&[Some(Doing::IsAnswered), Some(Doing::IsAnswered)]), "{seen:?}");
    assert_eq!(seen.last(), Some(&[None, None]));
    assert!(one.nudges().is_empty() && other.nudges().is_empty());
    one.end();
    other.end();
}

// ── What the person says while it goes on ────────────────────────────────

const NO_CENTS: &str = "No prices with cents, please!";

/// A model that does this as it is asked the time it is told, before it answers.
struct Meanwhile(Arc<dyn Inference>, Mutex<usize>, Box<dyn Fn() + Send + Sync>);

impl Inference for Meanwhile {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a engine::Picture>) -> Asked<'a, Result<String, Error>> {
        let mut left = self.1.lock().unwrap();
        *left = left.wrapping_sub(1);
        if *left == 0 {
            self.2();
        }
        self.0.ask(prompt, picture)
    }

    fn about(&self) -> Vec<(String, String)> {
        self.0.about()
    }
}

impl Run {
    /// As the model is asked for the `n`th time, this happens.
    fn while_asked(mut self, n: usize, does: impl Fn(&Arc<dyn Store>, &str) + Send + Sync + 'static) -> Run {
        let hands = self.hands.take().unwrap();
        let (asking, files, name) = (hands.asking.clone(), self.files.clone(), self.name.clone());
        let chosen = hands.choices().choose(None, None);
        let model: Arc<dyn Inference> = Arc::new(Meanwhile(asking(&chosen, Stand::default()), Mutex::new(n), Box::new(move || does(&files, &name))));
        self.hands = Some(Hands { asking: Arc::new(move |_, _| model.clone()), ..hands });
        self
    }
}

fn says(files: &Arc<dyn Store>, name: &str) {
    crate::quest::say(files, name, NO_CENTS).unwrap();
}

#[test]
fn who_works_is_told_what_the_person_says_before_the_next_step_and_all_after_have_it_in_their_letter() {
    let summary = "think [x]\nact [reply(made: all [1.1].)]";
    let run = Run::new("said", two(), &[("app", &[WRITE, WRITE, DONE, TRY, RIGHT, WRITE, DONE, TRY, RIGHT, summary])]).while_asked(1, says);
    assert_eq!(run.go(), Rest::Ended);
    // It is said to who was at work, and no turn was ended or thrown away for it.
    let maker = run.said(0);
    assert_eq!((maker.matches(NO_CENTS).count(), maker.contains(SAID_NOW)), (1, true), "{maker}");
    for turn in 1..=3 {
        let letter = run.said(turn);
        assert!(letter.contains(&format!("against what stands above:\n- {NO_CENTS}")), "{turn}: {letter}");
    }
    let job = run.job();
    assert_eq!((job.said[2].words.as_str(), job.said[2].to.clone(), job.unread().len()), (NO_CENTS, vec![1, 2], 0));
    run.end();
}

#[test]
fn who_has_handed_in_or_found_it_right_before_they_knew_is_asked_once_more() {
    // Said as the reply is written: the maker answers again, with the words.
    let run = Run::new("said-late", two()[..1].to_vec(), &[("app", &[WRITE, DONE, DONE, TRY, RIGHT])]).while_asked(2, says);
    assert_eq!(run.go(), Rest::Ended);
    assert!(run.said(0).contains(TO_WHO_MADE) && run.quest().turns[0].calls == 3);
    run.end();
    // The tester found it right without them: what it saw before shows nothing of that, so it looks again.
    let run = Run::new("said-later", two()[..1].to_vec(), &[("app", &[WRITE, DONE, TRY, RIGHT, RIGHT, TRY, RIGHT])]).while_asked(4, says);
    assert_eq!(run.go(), Rest::Ended);
    let tester = run.said(1);
    assert!(tester.contains(TO_WHO_TRIES) && tester.matches("cat a.py").count() > 2, "{tester}");
    assert_eq!(run.nudges(), [(Sign::OnlySaid, Some(true))]);
    run.end();
}

/// Nobody reads them for what is done: that is tried again with them, and nothing is lost.
#[test]
fn what_is_done_already_is_tried_again_with_the_words_where_nobody_could_say_what_they_concern() {
    let summary = "think [x]\nact [reply(made: all [1.1].)]";
    let run = Run::new("said-done", two(), &[("app", &[WRITE, DONE, TRY, RIGHT, WRITE, DONE, TRY, RIGHT, TRY, RIGHT, TRY, RIGHT, summary])]).while_asked(6, says);
    assert_eq!(run.go(), Rest::Ended);
    let on_first: Vec<bool> = run.quest().turns_on(&run.job().name, 1).map(|turn| turn.is_trying).collect();
    assert_eq!(on_first, [false, true, true]);
    assert!(run.job().said[2].to.contains(&1));
    run.end();
}

#[test]
fn one_sent_back_while_it_is_made_or_tried_is_let_go_and_what_needs_it_comes_after_it() {
    let summary = "think [x]\nact [reply(made: all [1.1].)]";
    let back = |files: &Arc<dyn Store>, name: &str| crate::quest::send_back(files, name, "1.1", "It is green. I said blue.").unwrap();
    // While the first is tried: that turn ends, and nothing of what it finds closes it.
    let run = Run::new("back-tried", two(), &[("app", &[WRITE, DONE, TRY, WRITE, DONE, TRY, RIGHT, WRITE, DONE, TRY, RIGHT, summary])]).while_asked(3, back);
    assert_eq!(run.go(), Rest::Ended);
    let quest = run.quest();
    let on: Vec<(usize, bool)> = quest.turns.iter().map(|turn| (turn.item, turn.is_trying)).collect();
    assert_eq!(on[..6], [(1, false), (1, true), (1, false), (1, true), (2, false), (2, true)]);
    assert!(quest.turns[1].came.contains("took it back") && run.said(2).contains("The person sent it back: It is green. I said blue."));
    let (first, since) = run.said(2).split_once("It is done when:").map(|(first, since)| (first.to_string(), since.to_string())).unwrap();
    assert!(!first.contains("I said blue.") && since.contains("holds, also against what stands above:\n- It is green.\n- I said blue."), "{since}");
    run.end();
    // While the second, which needs it, is made: that hands in, waits, and is tried after it.
    let run = Run::new("back-needed", two(), &[("app", &[WRITE, DONE, TRY, RIGHT, WRITE, DONE, WRITE, DONE, TRY, RIGHT, TRY, RIGHT, summary])]).while_asked(5, back);
    assert_eq!(run.go(), Rest::Ended);
    let on: Vec<(usize, bool)> = run.quest().turns.iter().map(|turn| (turn.item, turn.is_trying)).collect();
    assert_eq!(on[..6], [(1, false), (1, true), (2, false), (1, false), (1, true), (2, true)]);
    assert!(run.said(5).contains("is made again, since the person said: It is green. I said blue."));
    run.end();
}

#[test]
fn what_was_done_goes_on_in_its_folder_when_it_is_sent_back_after_the_end() {
    let run = Run::new("back-ended", two()[..1].to_vec(), &[("app", &[WRITE, DONE, TRY, RIGHT, WRITE, DONE, TRY, RIGHT])]);
    assert_eq!(run.go(), Rest::Ended);
    let before = run.quest();
    crate::quest::send_back(&run.files, &run.name, "1.1", "No cents.").unwrap();
    assert!(run.quest().ended.is_none() && run.quest().told.is_none());
    assert_eq!(run.go(), Rest::Ended);
    let (after, jobs) = (run.quest(), crate::quest::jobs(&run.files, &run.name).unwrap());
    assert_eq!((after.folder(), jobs.len(), after.ends.len()), (before.folder(), 2, 1));
    assert_eq!(after.turns[2].chat, format!("{}-2.1.1", run.name));
    // The item is told once, as the one it became.
    let record = Record::read(&run.files, &run.name).unwrap();
    assert_eq!((record.numbers().items, record.numbers().done, record.names()), (1, 1, vec!["2.1".to_string()]));
    assert!(after.told.unwrap().nutshell.contains("[2.1]"));
    run.end();
}

#[test]
fn one_that_is_stopped_by_words_ends_its_turn_and_the_rest_goes_on() {
    let leaves = |files: &Arc<dyn Store>, name: &str| job::change(files, &format!("{name}-1"), |job| job.leave(1, "they want no counter")).map(|_| ()).unwrap();
    let run = Run::new("left", two(), &[("app", &[WRITE, WRITE, DONE, TRY, RIGHT])]).while_asked(1, leaves);
    assert_eq!(run.go(), Rest::Ended);
    let told = run.quest().told.unwrap();
    assert!(matches!(run.job().items[0].state, State::Left { .. }) && told.nutshell.contains("Loud"), "{told:?}");
    assert!(run.said(1).contains("left out, as they wanted: they want no counter"));
    run.end();
    // The same as its last words are written: they come to nothing.
    let run = Run::new("left-late", two(), &[("app", &[WRITE, DONE, WRITE, DONE, TRY, RIGHT])]).while_asked(2, leaves);
    assert_eq!(run.go(), Rest::Ended);
    assert!(matches!(run.job().items[0].state, State::Left { .. }));
    run.end();
}

#[test]
fn a_sub_agent_works_in_its_role_and_is_told_what_was_written_for_it() {
    let mut run = Run::new("sub-agent", two()[..1].to_vec(), &[("app", &[WRITE, DONE, TRY, RIGHT])]);
    job::change(&run.files, &run.job().name, |job| {
        job.who = vec![job::SubAgent { name: "ear".into(), is: "tester".into(), told: "Loud is in capitals.".into(), without: Vec::new() }];
        job.items[0].tried_by = Some("ear".into());
        Ok(())
    })
    .unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(run.quest().turns[1].role, "ear");
    assert!(run.said(1).contains("For this:\n- Loud is in capitals.") && !run.said(0).contains("in capitals"));
    run.hands.as_mut().unwrap().lead = None;
    run.end();
}
