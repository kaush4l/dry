//! tests.rs: a yes holds for the quest it was given in and no other, through the app's own tool; what
//! the page says of each quest; and what its tools refuse.

use engine::{Markdown, Memory};
use gpui::{AppContext as _, TestAppContext, VisualTestContext};
use serde_json::json;

use super::sample::EVERY;
use super::sample::scenes::{FAHRENHEIT, PRIMES, THINGS, TODO};
use chat::quest::moment::Does as Runs;

use crate::tasks::Side;
use super::*;
use crate::store::Files as InAFolder;
use crate::tools;
use crate::view::Probe;

mod told;

fn run(command: &str) -> Thing {
    let wish = Wish::Work(chat::Machine::Computer, chat::Work::Run { folder: "quests/one".into(), command: command.into(), by: String::new() });
    thing(&wish, &Question { tool: "run".into(), ..Question::default() }, true)
}

/// Two quests ask for the same kind of thing. Yes for the first one is a yes to all of that kind in it,
/// and to nothing in the second, which is asked for itself.
#[gpui::test]
async fn a_yes_for_one_quest_does_not_hold_for_another(cx: &mut TestAppContext) {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let names = ["Yes test one", "Yes test two"].map(|wants| quest::give(&files, wants, &[]).unwrap().name);
    let ask = |name: &str, command: &str, cx: &mut TestAppContext| {
        let (files, name, thing) = (files.clone(), name.to_string(), run(command));
        let answered = cx.spawn(async move |mut cx| may(&files, &name, None, thing, &mut cx).await);
        cx.run_until_parked();
        answered
    };
    let asked = |name: &str| quest::quest(&files, name).unwrap().questions.len();
    let yes_for_this_quest = |name: &str, n: usize| {
        let at = quest::quest(&files, name).unwrap().questions[n].answers.iter().position(|answer| answer.does == asks::Does::YesForThisQuest).unwrap();
        waiting().answer(&files, name, n, at).unwrap();
    };
    let first = ask(&names[0], "python3 count.py a.txt", cx);
    yes_for_this_quest(&names[0], 0);
    assert!(first.await);
    assert!(ask(&names[0], "python3 count.py b.txt", cx).await, "the same kind, in the same quest: nobody is asked again");
    assert_eq!((asked(&names[0]), asked(&names[1])), (1, 0));
    let second = ask(&names[1], "python3 count.py a.txt", cx);
    let question = quest::quest(&files, &names[1]).unwrap().questions[0].clone();
    assert!(question.is_open(), "the other quest asks for itself");
    let no = question.answers.iter().position(|answer| answer.does == asks::Does::No).unwrap();
    waiting().answer(&files, &names[1], 0, no).unwrap();
    assert!(!second.await);
}

/// The person is shown what the app found: what would change, and what a press on it calls. A yes for the
/// quest never lets a model hand over a tool that asks, nor change what the app ships.
#[test]
fn a_page_that_hands_over_what_asks_is_shown_so_and_said_yes_to_once() {
    let store = crate::store::Database::in_memory();
    let page = |name: &str, content: &str| Wish::Create { kind: "page".into(), name: name.into(), text: format!("Notes.\n\n## content\n{content}\n") };
    let asked = |wish: &Wish| match desk::asked_in(&store, wish) {
        Some(question) => thing(wish, &question, desk::may_hold_for_more(&store, wish)),
        None => panic!("{wish:?}: nobody is asked"),
    };
    let plain = asked(&page("notes", "- label: One"));
    assert_eq!(plain.kind.as_deref(), Some("create a page"));
    assert!(plain.shown.starts_with("create the page notes:\n") && plain.shown.contains("a new file") && plain.shown.ends_with("- label: One"), "{}", plain.shown);
    let hands_over = asked(&page("notes", "- button: Next\n  - call: start-instance\n    - folder: ~/notes"));
    assert_eq!(hands_over.kind, None);
    assert!(hands_over.shown.contains("a press on it would call:\nstart") && hands_over.shown.contains("~/notes"), "{}", hands_over.shown);
    let shipped = Wish::Update { kind: "page".into(), name: "home".into(), text: "Home.\n\n## content\n- label: Mine\n".into() };
    assert_eq!(asked(&shipped).kind, None);
    let key = Wish::Create { kind: "key".into(), name: "cmd-e".into(), text: "- cmd-e: start-instance\n  - folder: ~/notes".into() };
    assert_eq!(asked(&key).kind, None);
    let hidden = thing(&Wish::Work(chat::Machine::Computer, chat::Work::Run { folder: "quests/one".into(), command: "ls \u{202e}a".into(), by: String::new() }), &Question { tool: "run".into(), ..Question::default() }, true);
    assert_eq!((hidden.kind, hidden.shown.as_str()), (None, "run: ls \\u{202e}a"));
}

fn sample(name: &str) -> Shown {
    EVERY.iter().find(|(known, _)| *known == name).unwrap().1.shown()
}

fn said(shown: &Shown, name: &str) -> Option<String> {
    shown.said.iter().find(|(known, _)| known == name).map(|(_, words)| words.clone())
}

/// The page of these files as a window that does the work has it, with nothing open and nobody at work.
fn plain(files: &Arc<dyn Files>, notes: &mut Vec<String>) -> Shown {
    shown::of(files, &by(&Opened::default(), None, Place::Here, &Now::default()), notes)
}

fn by<'a>(opened: &'a Opened, held: Option<&'a str>, place: Place, now: &'a Now) -> By<'a> {
    By { opened, place, now, rests: &|_| None, held, time: super::sample::now(), say: &dry_core::ui::LANGUAGES[0] }
}

/// The place of this name on the map: of a task, or of a part of one.
fn place<'a>(shown: &'a Shown, name: &str) -> &'a dry_core::Record {
    shown.going.iter().find(|one| &*one.words("name") == name).unwrap_or_else(|| panic!("{name}: {:?}", shown.going))
}

/// What is opened beside the map: each line's words, in one text.
fn beside(shown: &Shown) -> String {
    shown.open.lines.iter().flat_map(|line| &line.values).map(|(_, words)| words.as_str()).collect::<Vec<_>>().join("\n")
}

#[test]
fn one_sentence_says_what_needs_the_person_and_only_who_is_answered_is_at_work() {
    let empty = sample("empty");
    assert!(empty.questions.is_empty() && said(&empty, "nothing").is_some() && said(&empty, "steps").is_some_and(|steps| steps.lines().count() == 4));
    let three = sample("three");
    assert_eq!((said(&three, "needs").as_deref(), said(&three, "state")), (Some("Nothing needs you."), None));
    assert_eq!(said(&three, "stand").as_deref(), Some("3 are open · 1 is at work now · nothing is off"));
    let steps = |name: &str| place(&three, name).words("steps").to_string();
    // Who works on it, side by side: the one who makes it, the one who tries it, and the super agent.
    assert_eq!(steps("Films to see page"), "waits: app\nnext: tester\nnext: super agent");
    assert_eq!((steps("Create roll_two_dice.py, a Python program…"), steps("Create big_clock.html, a web page…")), ("made: builder\ngood: tester".into(), "now: builder\nnext: tester".into()));
    assert!(place(&three, "Films to see page").words("foot").starts_with("in line for local · 4"));
    assert!(place(&three, "Create big_clock.html, a web page…").words("foot").starts_with("local is writing · 4"));
    assert_eq!(&*place(&three, "Create cat_names.txt, a text file…").words("foot"), "after: Create big_clock.html, a web page…");
    assert_eq!((&*place(&three, "Create big_clock.html, a web page…").words("state"), place(&three, "Create roll_two_dice.py, a Python program…").some("state")), ("working", None));
    let needs = sample("needs-you");
    assert_eq!((needs.questions.len(), said(&needs, "needs").as_deref(), said(&needs, "state").as_deref()), (1, Some("1 needs you."), Some("needs-you")));
    // Who asks waits, whatever goes on.
    let films = place(&needs, "Films to see page");
    assert_eq!((&*films.words("state"), &*films.words("foot")), ("needs-you", "waits for you"));
    assert!(films.words("steps").starts_with("you: app"));
}

/// What the map says by its colors and signs is in words for whoever does not see them.
#[test]
fn each_place_is_told_whole_to_who_does_not_see_the_map() {
    let shown = sample("wrong");
    let spoken = place(&shown, TODO).words("spoken").to_string();
    for words in [TODO, "builder: ", "tester: ", "Found wrong: an error is in English"] {
        assert!(spoken.contains(words), "{words}: {spoken}");
    }
    assert!(shown.going.iter().all(|one| one.some("spoken").is_some()), "{:?}", shown.going);
    assert!(said(&shown, "stand").unwrap().contains("found wrong"), "{:?}", said(&shown, "stand"));
}

/// Of a change of the app the question says what and how large, and its lines are behind a press; a command is whole.
#[test]
fn a_change_of_the_app_is_asked_in_short_and_a_command_is_whole() {
    let shown = sample("needs-you");
    let asks = &shown.questions[0];
    assert_eq!((&*asks.words("thing"), &*asks.words("size")), ("create the page films-to-see", "It changes this app: 5 lines."));
    assert!(asks.words("lines").contains("- form: films") && !asks.words("thing").contains("form"));
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Tidy up.", &[]).unwrap().name;
    let question = asks::of_work(&files, &name, None, run("rm old.txt \\\n  and.txt")).unwrap();
    quest::change(&files, &name, |quest| Ok(quest.questions.push(question))).unwrap();
    let asks = plain(&files, &mut Vec::new()).questions.remove(0);
    assert!(asks.words("thing").contains("and.txt") && asks.some("lines").is_none() && asks.some("size").is_none(), "{asks:?}");
}

/// What went wrong is said before the line is cut, also of one that has no short name yet.
#[test]
fn a_task_that_went_wrong_says_so_before_it_says_all_that_was_asked() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let asks = |wants: &str| {
        let name = quest::give(&files, wants, &[]).unwrap().name;
        quest::change(&files, &name, |quest| Ok(quest.stopped = Some("Nothing answers at http://127.0.0.1:1/v1".into()))).unwrap();
        let shown = plain(&files, &mut Vec::new());
        shown.questions.iter().find(|one| one.id == name).unwrap().words("asks").to_string()
    };
    assert_eq!(asks("Make a very small page, bye.html, that says goodbye."), "Make a very small page…: It could not go on: Nothing answers at http://127.0.0.1:1/v1");
    assert_eq!(asks("Say hello."), "Say hello: It could not go on: Nothing answers at http://127.0.0.1:1/v1");
}

/// The question that waits longest stands on top of the map, and while the person writes none comes there that was not.
#[test]
fn one_question_is_on_top_and_no_other_takes_its_place_while_the_person_is_busy() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    EVERY.iter().find(|(known, _)| *known == "team").unwrap().1.fill(&files).unwrap();
    let (nothing, now) = (Opened::default(), Now::default());
    let with = |held: Option<&str>| shown::of(&files, &by(&nothing, held, Place::Here, &now), &mut Vec::new());
    let shown = with(None);
    assert_eq!((shown.questions.len(), shown.asked.as_deref()), (3, Some(shown.questions[0].id.as_str())));
    assert!(said(&shown, "asks").is_some() && ["advised-1", "advised-2", "advised-3", "go-on"].iter().any(|name| said(&shown, name).is_some()));
    let none = with(Some(""));
    assert!(none.asked.is_none() && said(&none, "asks").is_none(), "none was there when they began to write");
    assert_eq!(said(&none, "needs").as_deref(), Some("3 need you."), "that is said all the same");
    let last = shown.questions.last().unwrap().id.clone();
    assert_eq!(with(Some(&last)).asked, Some(last.clone()));
    // One that is opened has its own beside the map.
    let opened = Opened { quest: Some(last.clone()), ..Opened::default() };
    let open = shown::of(&files, &by(&opened, None, Place::Here, &now), &mut Vec::new()).open;
    assert_eq!(open.asks.iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), [last]);
}

/// Who waits for another change of the app is not at work, and its place says for whom.
#[test]
fn who_waits_for_another_is_not_at_work() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let sample = EVERY.iter().find(|(known, _)| *known == "one").unwrap().1;
    sample.fill(&files).unwrap();
    let mut now = sample.now(&files, 0);
    let going = |now: &Now| shown::of(&files, &by(&Opened::default(), None, Place::Here, now), &mut Vec::new()).going.remove(0);
    assert_eq!(&*going(&now).words("state"), "working");
    now.waits("Waits for the chat with ada, which changes the app now");
    assert_eq!((going(&now).some("state"), &*going(&now).words("foot")), (None, "Waits for the chat with ada, which changes the app now"));
}

/// Another window has no button that would do nothing there, and says of when what it shows is.
#[test]
fn a_window_that_cannot_answer_says_where_to() {
    let shown = sample("elsewhere");
    let buttons = |one: &dry_core::Record| one.values.iter().any(|(name, _)| name.starts_with("answer-") || name.starts_with("advised-") || name == "go-on");
    assert!(!shown.questions.iter().any(buttons) && shown.questions.iter().any(|one| one.some("where").is_some()));
    assert!(said(&shown, "stand").unwrap().contains("as of "), "{:?}", said(&shown, "stand"));
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    EVERY.iter().find(|(known, _)| *known == "elsewhere").unwrap().1.fill(&files).unwrap();
    let old = Now::read(&now::Place::of(&crate::store::Database::in_memory()));
    let shown = shown::of(&files, &by(&Opened::default(), None, Place::Elsewhere, &old), &mut Vec::new());
    assert!(said(&shown, "stand").unwrap().contains("not known"));
    assert!(!shown.going.iter().any(|one| &*one.words("state") == "working"));
}

/// Only what somebody is to go on with waits: what nobody has begun has no sign yet, and what is stopped says so.
#[test]
fn what_nobody_has_begun_waits_for_nothing_and_what_is_stopped_has_its_sign() {
    let thirty = sample("thirty");
    let first = |name: &str| (place(&thirty, name).words("signs").lines().next().unwrap_or_default().to_string(), place(&thirty, name).words("foot").to_string());
    assert_eq!(first("Tidy the notes page"), ("next: ".into(), "not begun yet".into()));
    assert_eq!(first("Timer for the oven").0, "off: ");
}

/// What was kept open before there was a map, with how deep it was read, opens in short.
#[test]
fn what_was_kept_open_before_the_map_still_opens() {
    let store = crate::store::Database::in_memory();
    crate::store::Store::write(&store, "quests", None, &json!({ "opened": { "quest": "shop", "item": "1.2", "depth": "deep dive", "all": "no" } }), &json!(null)).unwrap();
    let opened = Opened::read(&store);
    assert_eq!((opened.quest.as_deref(), opened.item.as_deref(), opened.side, opened.page), (Some("shop"), Some("1.2"), Side::Short, None));
}

/// What goes on is said with a clock, whatever it is; and a model that says nothing for long can be stopped.
#[test]
fn each_moment_of_the_work_is_said_with_a_clock_and_one_that_says_nothing_can_be_stopped() {
    let sample = EVERY.iter().find(|(name, _)| *name == "three").unwrap().1;
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    sample.fill(&files).unwrap();
    let shown = |does: Runs, words: Option<&str>, seconds: i64| {
        let mut now = sample.now(&files, 0);
        now.all_do(does, words, seconds);
        let shown = shown::of(&files, &by(&Opened::default(), None, Place::Here, &now), &mut Vec::new());
        let said = |name: &str| shown.said.iter().find(|(is, _)| is == name).map(|(_, words)| words.clone());
        assert_eq!(said("needs").unwrap() == "Nothing needs you.", place(&shown, "Create big_clock.html, a web page…").some("stop").is_none(), "the page says so too: {:?}", shown.said);
        place(&shown, "Create big_clock.html, a web page…").clone()
    };
    let foot = |one: &dry_core::Record| one.words("foot").to_string();
    let asked = shown(Runs::IsAnswered, None, 5);
    assert!(foot(&asked).starts_with("waits for local to answer · 5 s"), "{}", foot(&asked));
    assert!(asked.some("stop").is_none());
    let thinks = shown(Runs::Thinks, Some("The digits\n  first"), 5);
    assert!(foot(&thinks).starts_with("local is thinking · ") && &*thinks.words("says") == "The digits first", "{thinks:?}");
    let runs = shown(Runs::Runs("terminal.run".into()), Some("cargo test"), 700);
    assert!(foot(&runs).starts_with("runs terminal.run · 11 min") && &*runs.words("says") == "cargo test" && runs.some("stop").is_none(), "a command may take its time: {runs:?}");
    let quiet = shown(Runs::IsAnswered, None, 130);
    assert!(foot(&quiet).starts_with("nothing from local · 2 min 10 s"), "{}", foot(&quiet));
    assert_eq!((&*quiet.words("stop"), &*quiet.words("state")), ("Stop", "needs-you"));
}

/// In short: where it stands, what comes next, what was asked. In its details: a page for each way to look at it.
#[test]
fn what_is_opened_says_where_it_stands_and_in_its_details_how() {
    let short = sample("short");
    let head = &short.open.opened[0];
    assert_eq!((&*head.words("name"), &*head.words("parent")), ("Create big_clock.html, a web page…", THINGS));
    let words = beside(&short);
    assert!(words.contains("Local is writing · 4") && words.contains("as wide as the page") && words.contains("green digits on black"), "{words}");
    assert!(short.open.tabs.is_empty() && short.open.who.len() == 2);
    let steps = sample("steps");
    assert_eq!(steps.open.tabs.iter().map(|tab| tab.words("text").to_string()).collect::<Vec<_>>(), ["Steps", "Files", "Judged", "About"]);
    // Each step is a line in plain words; the last one that is over is open, with all that was shown, said, done and got.
    let line = |at: usize| steps.open.lines.iter().find(|line| line.some("place").is_some_and(|place| *place == at.to_string())).unwrap_or_else(|| panic!("{at}: {:?}", steps.open.lines));
    assert_eq!([1, 2, 4, 5].map(|at| line(at).words("text").to_string()), ["files.look: no tool is named files.look", "opened 4 files and skills", "wrote big_clock.html", "its model is writing"].map(str::to_string));
    assert_eq!([1, 2, 3, 5].map(|at| line(at).words("sign").to_string()), ["failed", "did", "failed", "now"].map(str::to_string));
    assert_eq!(steps.open.lines.iter().filter(|line| line.some("place").is_some() && line.some("open").is_some()).count(), 1);
    let words = beside(&steps);
    assert!(["files.write(", "wrote big_clock.html"].iter().all(|part| words.contains(part)), "{words}");
    let files = beside(&sample("files"));
    assert!(files.contains("big_clock.html") && files.contains("<!DOCTYPE html>"), "{files}");
    let proof = beside(&sample("proof"));
    assert!(proof.contains("Running python3 roll_two_dice.py") && proof.contains("cp roll_two_dice.py /tmp") && proof.contains("5 2"), "{proof}");
    let about = beside(&sample("about"));
    assert!(about.contains("the folder itself") && about.contains("the app's one model"), "{about}");
}

/// What was found wrong is there with what it was judged against, and the try it was found in is one of several.
#[test]
fn a_try_that_was_found_wrong_is_kept_beside_the_one_that_goes_on() {
    let shown = sample("found-wrong");
    let tries: Vec<(String, String)> = shown.open.tries.iter().map(|one| (one.words("text").to_string(), one.words("about").to_string())).collect();
    assert_eq!(tries, [("Try 1".to_string(), "found wrong".to_string()), ("Try 2".to_string(), "being made".to_string())]);
    let words = beside(&shown);
    for part in ["All that todo.py prints is in German", "‘error: no task 99’", "python3 todo.py done 99"] {
        assert!(words.contains(part), "{part}: {words}");
    }
    // Of what was off with it, what it was told stands beside what the person had said.
    let words = beside(&sample("nudge"));
    assert!(words.contains("chess.py") && words.contains("Put it back as it was") && words.contains("“There is no chess.py yet. Write it first, plainly, then measure it.”"), "{words}");
}

#[test]
fn the_super_agent_is_opened_like_a_task_with_what_it_did_and_decided() {
    let shown = sample("super");
    assert_eq!(&*shown.open.opened[0].words("name"), "Super agent");
    assert!(shown.going.iter().all(|one| one.some("open").is_none()) && said(&shown, "lead-open").as_deref() == Some("short"));
    let steps = sample("super-steps");
    assert!(beside(&steps).contains("job.start("), "{:?}", steps.open.lines);
}

#[test]
fn what_is_done_says_what_came_of_it_and_opens_like_the_others() {
    let done = sample("done");
    assert!(done.done[0].words("nutshell").ends_with("the page turns green."), "all of it, and no name of an item");
    assert!(done.open == Default::default());
    let short = beside(&sample("done-opened"));
    assert!(short.contains("the page turns green."), "{short}");
    assert_eq!(&*sample("done-details").open.sides.iter().find(|side| side.some("open").is_some()).unwrap().words("side"), "details");
}

#[test]
fn what_the_person_said_to_an_open_task_stands_there_and_only_what_is_made_is_sent_back() {
    let shown = sample("guided");
    let words = beside(&shown);
    assert!(words.contains("Let the week begin on Monday") && shown.open.opened[0].some("say").is_some(), "{words}");
    // Only what is made can be sent back, and it is named with its own number.
    assert!(shown.open.opened[0].some("back").is_none_or(|item| *item == *"1.3"));
    assert_eq!(&*sample("proof").open.opened[0].words("back"), "1.1");
    assert!(sample("short").open.opened[0].some("back").is_none() && sample("whole").open.opened[0].some("back").is_none());
    // One sent back after its end is among those that go on, and says why.
    let back = sample("sent-back");
    assert!(back.done.is_empty() && place(&back, FAHRENHEIT).words("why").contains("Write the unit behind it"), "{:?}", back.going);
    assert!(place(&back, FAHRENHEIT).words("steps").ends_with("said back: you"));
}

/// Work that was let go of as the app closed goes on: nobody found anything wrong with it.
#[test]
fn what_was_begun_before_is_not_said_to_be_wrong() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Make a timer.", &[]).unwrap().name;
    let job = chat::job::start(&files, &name, "Make a timer.", vec![chat::job::Item::new("The timer", &[1], "builder", &[], "it rings")], &[], &super::sample::roles()).unwrap().name;
    quest::change(&files, &name, |quest| Ok(quest.turns.push(chat::quest::Turn { job: job.clone(), item: 1, role: "builder".into(), ..Default::default() }))).unwrap();
    let steps = || {
        let shown = plain(&files, &mut Vec::new());
        (shown.going[0].words("steps").to_string(), shown.going[0].some("why").map(|why| why.to_string()))
    };
    chat::job::change(&files, &job, |job| {
        job.begin(1)?;
        job.go_on()
    }).unwrap();
    assert_eq!(steps(), ("waits: builder\nnext: tester\nnext: super agent".to_string(), None));
    chat::job::change(&files, &job, |job| {
        job.begin(1)?;
        job.did(1, "builder", "made")?;
        job.wrong(1, "tester", "It has no page.", 2)
    }).unwrap();
    assert_eq!(steps(), ("waits: builder\nwrong back: tester\nnext: super agent".to_string(), Some("Found wrong: It has no page.".to_string())));
}

/// Work is never ended for its length, and nothing asks about it: what is open says it, beside the stop.
#[test]
fn the_line_of_what_has_gone_on_for_long_says_so() {
    use chat::quest::{By, Nudge, Turn, watch::Sign};
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Make a timer.", &[]).unwrap().name;
    let job = chat::job::start(&files, &name, "Make a timer.", vec![chat::job::Item::new("The timer", &[1], "builder", &[], "it rings")], &[], &super::sample::roles()).unwrap().name;
    let nudge = || Nudge { job: job.clone(), item: 1, is_trying: false, chat: "j.1.1".into(), sign: Sign::NothingMoves, fact: "40 calls were made".into(), what: "40".into(), did: "it was told".into(), by: By::Code, helped: None, round: 0, at: String::new() };
    quest::change(&files, &name, |quest| Ok(quest.turns.push(Turn { job: job.clone(), item: 1, chat: "j.1.1".into(), ..Turn::default() }))).unwrap();
    let note = || {
        let shown = shown::of(&files, &by(&Opened { quest: Some(name.clone()), ..Opened::default() }, None, Place::Here, &Now::default()), &mut Vec::new());
        assert!(shown.questions.is_empty());
        Some(beside(&shown)).filter(|words| words.contains("120 calls"))
    };
    for _ in 0..2 {
        quest::change(&files, &name, |quest| Ok(quest.nudges.push(nudge()))).unwrap();
    }
    assert_eq!(note(), None);
    quest::change(&files, &name, |quest| Ok(quest.nudges.push(nudge()))).unwrap();
    assert!(note().is_some());
}

/// The work goes on by what ships, and whoever opens the page is told why their own is not used.
#[test]
fn a_file_of_the_watching_that_is_refused_is_told_with_its_line() {
    let kept: Arc<dyn engine::Files> = Arc::new(Memory::default());
    let files: Arc<dyn Files> = Arc::new(Markdown::new(kept.clone()));
    let notes = || {
        let mut notes = Vec::new();
        plain(&files, &mut notes);
        notes
    };
    kept.write("cycles/quest.md", "---\nmany: 60\n---\n").unwrap();
    assert_eq!(notes(), Vec::<String>::new());
    kept.write("cycles/quest.md", "---\nmany: 6\n---\n").unwrap();
    kept.write("cycles/request.md", "---\nsteps: ask\n---\n").unwrap();
    let notes = notes();
    assert_eq!(notes.len(), 2);
    assert!(notes[0].contains("cycles/request.md:2: steps: unknown field") && notes[1].ends_with("cycles/quest.md:2: many: \"6\" is not a whole number from 10 to 1000"), "{notes:?}");
}

/// What a person can do on the page, by the tools behind it, in a folder of its own.
#[test]
fn each_tool_of_the_page_writes_the_record_and_refuses_what_cannot_be() {
    let folder = std::env::temp_dir().join(format!("dry-quests-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let store = InAFolder::new(&folder);
    let call = |tool: &str, with: Value| tools::call(&store, tool, with);
    assert!(call("give_quest", json!({ "wants": "  " })).is_err());
    call("give_quest", json!({ "wants": "Make a timer for tea" })).unwrap();
    let files = store.agents().unwrap();
    let name = quest::quests(&files).unwrap().remove(0);
    let is_stopped = || quest::quest(&files, &name).unwrap().stopped.is_some();
    assert!(call("forget_quest", json!({ "quest": name })).unwrap_err().contains("stop it first"));
    call("stop_quest", json!({ "quest": name })).unwrap();
    assert!(is_stopped());
    call("go_on_with_quest", json!({ "quest": name })).unwrap();
    assert!(!is_stopped());
    assert!(call("open_quest", json!({ "quest": name, "depth": "deeper" })).is_err());
    assert!(call("open_quest", json!({ "quest": name, "depth": "deep-dive" })).unwrap().contains("Make a timer for tea"));
    assert_eq!(Opened::read(&store), Opened { quest: Some(name.clone()), ..Opened::default() });
    // The side is kept for whatever is opened next, a page is one of the details, and what was picked goes with the task.
    call("open_quest", json!({ "quest": name, "page": "files", "turn": "2", "step": "3" })).unwrap();
    let opened = Opened::read(&store);
    assert_eq!((opened.side, opened.page.as_deref(), opened.turn, opened.step), (Side::Details, Some("files"), Some(2), Some(3)));
    assert!(call("open_quest", json!({ "quest": name, "page": "pages" })).is_err() && call("open_quest", json!({ "quest": name, "side": "long" })).is_err());
    call("open_quest", json!({})).unwrap();
    assert_eq!((Opened::read(&store).quest, Opened::read(&store).side), (None, Side::Details));
    // A question nobody asks, and numbers from 1.
    assert!(call("answer_quest", json!({ "quest": name, "question": "1", "answer": "1" })).is_err());
    assert!(call("answer_quest", json!({ "quest": name, "question": "0", "answer": "1" })).is_err());
    // More is said to it, and not to one that is not there; an item is sent back where there is one.
    call("give_quest", json!({ "wants": "It rings twice", "quest": name })).unwrap();
    assert_eq!(quest::quest(&files, &name).unwrap().later[0].words, "It rings twice");
    assert_eq!(quest::quests(&files).unwrap().len(), 1, "it is no new one");
    assert!(call("give_quest", json!({ "wants": "x", "quest": "no-such" })).is_err() && call("give_quest", json!({ "wants": " ", "quest": name })).is_err());
    assert!(call("give_quest", json!({ "wants": "x", "quest": name, "item": "1.1" })).unwrap_err().contains("no such item"));
    assert!(call("give_quest", json!({ "wants": "x", "item": "1.1" })).unwrap_err().contains("of which quest"));
    call("stop_quest", json!({ "quest": name })).unwrap();
    call("forget_quest", json!({ "quest": name })).unwrap();
    assert!(quest::quests(&files).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

/// Not a check: it lays each sample in a state folder of its own under `DRY_SAMPLES`, light, dark and in Spanish, to
/// take pictures of (`dry --picture page.png super-agent 375`, from that folder).
#[test]
#[ignore = "makes folders to take pictures of: run by hand, with DRY_SAMPLES set"]
fn the_samples_are_laid_out_to_be_pictured() {
    let root = std::path::PathBuf::from(std::env::var("DRY_SAMPLES").expect("DRY_SAMPLES names an empty folder"));
    for (name, sample) in EVERY {
        for look in ["light", "dark", "es"] {
            let store = InAFolder::new(&root.join(format!("{name}-{look}")).join(crate::state::FOLDER));
            let files = store.agents().unwrap();
            chat::save_settings(&files, &chat::Settings { base: "http://127.0.0.1:9/v1".into(), model: "local".into(), ..chat::Settings::default() }).unwrap();
            sample.fill(&files).unwrap();
            sample.opened(&files).keep(&store).unwrap();
            Writes::default().keep(&sample.now(&files, 0).for_long(), &now::Place::of(&store));
            tools::call(&store, "set_preferences", json!({ "variation": if look == "dark" { "dark" } else { "light" }, "language": if look == "es" { "es" } else { "en" } })).unwrap();
            store.write(crate::state::ARRANGED, None, &json!({ "window": { "left": "0", "top": "0", "width": "1280", "height": "860" } }), &Value::Null).unwrap();
        }
    }
}

/// The boxes the page has as it is drawn now.
fn boxes(cx: &mut VisualTestContext) -> Vec<(String, gpui::Bounds<gpui::Pixels>)> {
    cx.update(|window, cx| {
        let size = window.viewport_size();
        cx.set_global(Probe::of(size.width.into(), size.height.into()));
        window.refresh();
    });
    cx.run_until_parked();
    cx.update(|_, cx| cx.remove_global::<Probe>().boxes)
}

/// The super agent's page of this sample, in the app's window.
fn window<'a>(folder: &std::path::Path, name: &str, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    let store = InAFolder::new(folder);
    let files = store.agents().unwrap();
    EVERY.iter().find(|(known, _)| *known == name).unwrap().1.fill(&files).unwrap();
    tools::call(&store, "set_preferences", json!({ "page": ask::PAGE })).unwrap();
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(crate::StateSource::Folder(folder.to_path_buf()));
        cx.set_global(crate::view::Asked(None));
        crate::reload(cx).unwrap();
    });
    let window = cx.add_window(|window, cx| {
        let stage = cx.new(crate::view::Stage::new);
        gpui_component::Root::new(stage, window, cx)
    });
    let cx = VisualTestContext::from_window(window.into(), cx).into_mut();
    cx.simulate_resize(gpui::size(gpui::px(1120.), gpui::px(900.)));
    cx.run_until_parked();
    cx
}

/// The boxes of the map's places, by the task and the part each is of.
fn on_the_map(cx: &mut VisualTestContext) -> Vec<(String, gpui::Bounds<gpui::Pixels>)> {
    boxes(cx).into_iter().filter_map(|(id, at)| Some((id.strip_suffix("/1 (place)")?.split_once("/2/1/")?.1.to_string(), at))).collect()
}

#[gpui::test]
fn a_place_is_opened_and_left_with_the_keys_and_the_map_is_walked_with_the_arrows(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("dry-map-keys-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let page = window(&root, "three", cx);
    let open = || {
        let opened = Opened::read(crate::state::open(&root).unwrap().as_ref());
        opened.quest.map(|quest| format!("{quest}{}", opened.item.map(|item| format!("/{item}")).unwrap_or_default()))
    };
    let places = on_the_map(page);
    assert_eq!(places.len(), 7, "one for each task, three for the parts, and one where they join: {places:?}");
    let (first, at) = places.iter().min_by(|one, other| (one.1.top(), one.1.left()).partial_cmp(&(other.1.top(), other.1.left())).unwrap()).unwrap().clone();
    // (By its head: its foot may be under the end of the page.)
    // (Wide enough for the map to stay beside what is open.)
    page.simulate_click(at.origin + gpui::point(gpui::px(24.), gpui::px(24.)), gpui::Modifiers::default());
    page.run_until_parked();
    assert_eq!(open().as_ref(), Some(&first));
    // Down goes to the nearest below it, and opens that while one is open.
    page.simulate_keystrokes("down");
    page.run_until_parked();
    let second = open().unwrap();
    let top = |name: &str| places.iter().find(|(known, _)| known == name).unwrap().1.top();
    assert!(second != first && top(&second) > top(&first), "{second}");
    page.simulate_keystrokes("escape");
    page.run_until_parked();
    assert_eq!(open(), None);
    let _ = std::fs::remove_dir_all(&root);
}

/// Something is asked while the person is about to press or to write: what comes above the map moves no box. (That
/// nothing moves while the work goes on is seen by `--check`, for every sample at every size.)
#[gpui::test]
fn the_box_stays_where_it_is_when_something_is_asked(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("dry-map-still-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let page = window(&root, "three", cx);
    let files = InAFolder::new(&root).agents().unwrap();
    let stands = |page: &mut VisualTestContext| {
        boxes(page).into_iter().filter(|(id, _)| id.ends_with("(questbox)")).collect::<Vec<_>>()
    };
    let before = stands(page);
    let name = quest::quests(&files).unwrap().into_iter().find(|name| name.contains("primes")).unwrap();
    let question = asks::of_work(&files, &name, None, run("npm install vite")).unwrap();
    quest::change(&files, &name, |quest| Ok(quest.questions.push(question))).unwrap();
    page.update(|_, cx| crate::reload(cx).unwrap());
    page.run_until_parked();
    assert!(!before.is_empty());
    assert_eq!(stands(page), before);
    let _ = std::fs::remove_dir_all(&root);
}

/// Through a window as a person has it: a press puts the words in the box and gives nothing; typing
/// goes on after them, since the box has the keys; and an emptied box offers them again.
#[gpui::test]
fn a_thing_to_say_is_put_in_the_box_and_not_sent(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("dry-tries-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let page = window(&root, "empty", cx);
    let given = || chat::quest::quests(&InAFolder::new(&root).agents().unwrap()).unwrap();
    let offered = page.debug_bounds("try-1").expect("offered while the box is empty");
    page.simulate_mouse_move(offered.center(), None, gpui::Modifiers::default());
    page.simulate_click(offered.center(), gpui::Modifiers::default());
    page.run_until_parked();
    assert!(page.debug_bounds("try-1").is_none(), "the box has words now");
    assert!(given().is_empty(), "nothing is sent before the person sends it");
    // As many presses as the words have letters, and one for what is typed after them.
    page.simulate_input("!");
    let letters = dry_core::ui::LANGUAGES[0].say(dry_core::ui::word::QUESTS_TRY_TEST).chars().count();
    page.simulate_keystrokes(&vec!["backspace"; letters].join(" "));
    page.run_until_parked();
    assert!(page.debug_bounds("try-1").is_none(), "one letter is left, so the typing went on after the words");
    page.simulate_keystrokes("backspace");
    page.run_until_parked();
    assert!(page.debug_bounds("try-1").is_some(), "offered again");
    let _ = std::fs::remove_dir_all(&root);
}

/// What is typed for one quest is said to that one: it waits there while another is open, and while it ends.
#[gpui::test]
fn the_box_of_an_open_loop_keeps_its_words_and_its_quest_until_they_are_sent(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("dry-loop-box-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let open = |quest: &str, cx: &mut VisualTestContext| {
        tools::call(crate::state::open(&root).unwrap().as_ref(), "open_quest", json!({ "quest": quest })).unwrap();
        cx.update(|_, cx| crate::reload(cx).unwrap());
        cx.run_until_parked();
    };
    let cx = window(&root, "team", cx);
    cx.simulate_resize(gpui::size(gpui::px(1120.), gpui::px(4000.)));
    let files = InAFolder::new(&root).agents().unwrap();
    let (tracker, warm) = ("make-me-a-habit-tracker", "make-the-dark-look");
    // (The lowest on the page: the one at the top gives a new task.)
    let own = |cx: &mut VisualTestContext| {
        let mut every: Vec<_> = boxes(cx).into_iter().filter(|(id, _)| id.ends_with("(questbox)")).collect();
        every.sort_by(|one, other| one.1.top().partial_cmp(&other.1.top()).unwrap());
        every.last().unwrap().1
    };
    let types = |words: &str, cx: &mut VisualTestContext| {
        let at = own(cx);
        cx.simulate_click(gpui::point(at.left() + gpui::px(40.), at.top() + gpui::px(12.)), gpui::Modifiers::default());
        cx.simulate_input(words);
        cx.run_until_parked();
    };
    let said = |name: &str| quest::jobs(&files, name).unwrap().iter().flat_map(|job| job.said.iter().filter(|one| one.at.is_some()).map(|one| one.words.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    open(tracker, cx);
    types("No prices", cx);
    open(warm, cx);
    let before = own(cx).top();
    types("Browner", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(own(cx).top(), before, "what happened since stands below it, and does not move it");
    assert_eq!((said(warm), said(tracker)), (vec!["Browner".to_string()], Vec::new()));
    // The first ends as its words stand there: they are said to it all the same, and it goes on.
    quest::end(&files, tracker).unwrap();
    open(tracker, cx);
    types("", cx);
    cx.simulate_keystrokes("end");
    cx.simulate_input(" with cents");
    // (Sent from the middle of a word: nothing is put in there.)
    cx.simulate_keystrokes("left left enter");
    cx.run_until_parked();
    let kept = quest::quest(&files, tracker).unwrap();
    assert_eq!((kept.later.iter().map(|later| later.words.as_str()).collect::<Vec<_>>(), kept.ended), (vec!["No prices with cents"], None));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn rounds_stand_as_bars_and_only_one_that_was_measured_has_a_number() {
    let steps = |shown: &Shown, name: &str| place(shown, name).words("steps").to_string();
    // How it is measured was made and tried first: it has no place of its own on the map, and is a line in what is open.
    let shown = sample("rounds");
    assert_eq!(steps(&shown, PRIMES), "waits: builder\nnext back: measured\nnext: tester\nnext: super agent\nkept: 319: before\nkept: 46.4: 1\nbest: 22.7: 2\naside: 25.7: 3\ngoing: : 4");
    assert!(beside(&shown).contains("ms for the primes up to 200,000: 22.7 at best, 319 before") && beside(&shown).contains("A way to measure it"), "{}", beside(&shown));
    // The best has its tick once somebody tried it.
    let shown = sample("rounds-seen");
    let bars = steps(&shown, "A faster shop page");
    assert!(bars.contains("seen: 470: 4") && !bars.contains("going") && bars.contains("wanted: 500:"), "{bars}");
}

/// The round that made the number is in sight, and one that only mends is no gain.
#[test]
fn a_round_says_whether_it_is_better_or_only_no_worse() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Make it short.", &[]).unwrap().name;
    let mut item = chat::job::Item::new("chess.py", &[1], "builder", &[], "it is short");
    item.rounds = Some(chat::job::rounds::Rounds::of("letters"));
    let items = chat::job::rounds::with_measures(vec![item], 1).unwrap();
    let job = chat::job::start(&files, &name, "Make it short.", items, &[], &super::sample::roles()).unwrap().name;
    let change = |rule: &dyn Fn(&mut chat::job::Job) -> Result<(), String>| chat::job::change(&files, &job, rule).unwrap();
    let ran = [engine::Called::new("terminal.run", "sh measure/run.sh", Ok("200".to_string()))];
    let round = |runs: &[f64]| {
        change(&|job| job.round_is_there(2, 2, 6));
        change(&|job| job.begin(2));
        change(&|job| job.did(2, "builder", "one thing"));
        change(&|job| job.measured(2, Ok(runs.to_vec()), "2026-12-24T10:00:00Z", 2));
    };
    change(&|job| job.begin(1));
    change(&|job| job.did(1, "builder", "made it"));
    // Said while both were open: the measure is not what they mean, and the one that is done was not told.
    change(&|job| job.hear("With comments.", "2026-12-24T09:00:00Z"));
    change(&|job| Ok((1..=2).for_each(|n| job.is_told(n))));
    change(&|job| job.right(1, "tester", "it says 200", &ran));
    change(&|job| job.measured(2, Ok(vec![200.]), "2026-12-24T10:00:00Z", 2));
    [150., 90., 95., 95., 95., 95., 95., 95.].iter().for_each(|number| round(&[*number]));
    change(&|job| job.wrong(2, "tester", "it has no king", 2));
    [150., 150., 150., 150., 150., 150.].iter().for_each(|number| round(&[*number]));
    quest::change(&files, &name, |quest| Ok(quest.turns.clear())).unwrap();
    let opened = Opened { quest: Some(name.clone()), side: Side::Details, page: Some("about".into()), ..Opened::default() };
    let shown = shown::of(&files, &by(&opened, None, Place::Here, &Now::default()), &mut Vec::new());
    let bars: Vec<String> = shown.going[0].words("steps").lines().filter(|line| ["kept", "best"].iter().any(|sign| line.starts_with(sign))).take(3).map(str::to_string).collect();
    assert_eq!(bars, ["kept: 200: before", "kept: 150: 1", "best: 150: 9"]);
    let words = beside(&shown);
    let went = |round: &str| words.lines().skip_while(|line| !line.contains(round)).nth(3).unwrap_or_default().to_string();
    assert!(went("round 9: 150").contains("no better, and kept"), "{words}");
    let short = beside(&shown::of(&files, &by(&Opened { quest: Some(name), ..Opened::default() }, None, Place::Here, &Now::default()), &mut Vec::new()));
    assert!(short.contains("letters: 150 at best") && short.contains("“With comments.”"), "{short}");
}

/// Each part has its own place, who has it and how it stands; and why they go in turn is said.
#[test]
fn parts_stand_beside_each_other_each_with_who_has_it() {
    let shown = sample("parts");
    let foot = |name: &str| place(&shown, name).words("foot").split(" · ").next().unwrap().to_string();
    assert_eq!(["The front page", "The week's breads", "The order form", "The whole site"].map(foot), ["seen and good", "in line for local", "local is writing", "after: The week's breads"].map(str::to_string));
    let site = place(&shown, "Site for Anna's bakery");
    assert!(shown.going.iter().filter(|one| one.some("within").as_deref() == Some(&*site.words("key"))).count() == 6, "five parts, and where they join: {:?}", shown.going);
    let shown = sample("parts-in-turn");
    assert!(beside(&shown).contains("One after another: the model answers one at a time."), "{}", beside(&shown));
}

/// A yes that one of them waits for is that one's alone: the other is at work.
#[test]
fn a_question_to_one_part_leaves_the_others_at_work() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let sample = EVERY.iter().find(|(known, _)| *known == "parts").unwrap().1;
    sample.fill(&files).unwrap();
    let now = sample.now(&files, 0);
    let name = "make-a-small-site-for";
    let states = |item: usize| {
        let question = asks::of_work(&files, name, Some((format!("{name}-1"), item)), run("npm install vite")).unwrap();
        assert_eq!(question.why, format!("The {} needs it for \"{}\".", if item == 4 { "tester" } else { "builder" }, if item == 4 { "The order form" } else { "The week's breads" }));
        quest::change(&files, name, |quest| Ok(quest.questions = vec![question])).unwrap();
        let shown = shown::of(&files, &by(&Opened::default(), None, Place::Here, &now), &mut Vec::new());
        ["The week's breads", "The order form"].map(|part| place(&shown, part).some("state").map(|state| state.to_string()).unwrap_or_default())
    };
    assert_eq!(states(3), ["needs-you", "working"]);
    assert_eq!(states(4), ["", "needs-you"]);
}
