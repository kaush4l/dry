//! tests.rs: a yes holds for the quest it was given in and no other, through the app's own tool; what
//! the page says of each quest; and what its tools refuse.

use engine::{Markdown, Memory};
use gpui::{AppContext as _, TestAppContext, VisualTestContext};
use serde_json::json;

use super::sample::EVERY;
use super::shown::Depth;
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
    Shown::of(files, &by(&Opened::default(), None, Place::Here, &Now::default()), notes)
}

fn by<'a>(opened: &'a Opened, held: Option<&'a str>, place: Place, now: &'a Now) -> By<'a> {
    By { opened, place, now, rests: &|_| None, held, say: &dry_core::ui::LANGUAGES[0] }
}

#[test]
fn one_sentence_says_what_needs_the_person_and_only_who_is_answered_is_at_work() {
    let empty = sample("empty");
    assert!(empty.questions.is_empty() && said(&empty, "needs").is_none() && said(&empty, "nothing").is_some());
    let three = sample("three");
    assert_eq!((said(&three, "needs").as_deref(), said(&three, "state")), (Some("Nothing needs you."), None));
    assert_eq!(said(&three, "stand").as_deref(), Some("3 are open · 1 is at work now · 1 was off, and was seen to"));
    let line = |shown: &Shown, name: &str| shown.going.iter().find(|one| &*one.words("name") == name).map(|one| (one.words("state").to_string(), one.words("doing").to_string())).unwrap();
    assert_eq!(line(&three, "Habit tracker"), ("working".to_string(), "4 of 6 · the tester tries it · 2 min".to_string()));
    assert_eq!(line(&three, "Warmer dark look"), ("waiting".to_string(), "waits for the model · the tester tries it · 2 min".to_string()));
    let steps = |name: &str| three.going.iter().find(|one| &*one.words("name") == name).unwrap().words("steps").to_string();
    assert_eq!(steps("Warmer dark look"), "good: made\nwaits: is tried\nnext: as you said");
    assert!(steps("Habit tracker").starts_with("good: Where the habits are kept\n") && steps("Habit tracker").ends_with("now: The page as a whole\nnext: How it is started"));
    let needs = sample("needs-you");
    assert_eq!((needs.questions.len(), said(&needs, "needs").as_deref(), said(&needs, "state").as_deref()), (3, Some("3 need you."), Some("needs-you")));
    // Who asks waits, whatever goes on; and its card stays where it is.
    assert_eq!(line(&needs, "Timer for the oven"), ("needs-you".to_string(), "waits for you".to_string()));
}

/// The oldest question is whole, and each other one a line. While a quest is open only its own is whole, and
/// while the person writes none comes that was not there.
#[test]
fn one_question_is_whole_and_no_other_takes_its_place_while_the_person_is_busy() {
    let whole = |shown: &Shown| shown.questions.iter().filter(|one| one.some("title").is_some()).map(|one| one.id.clone()).collect::<Vec<_>>();
    let needs = sample("needs-you");
    assert_eq!(whole(&needs).len(), 1);
    let asks = needs.questions.iter().find(|one| one.some("title").is_some()).unwrap();
    assert!(asks.words("thing").contains("npm install vite") && ["advised-1", "advised-2", "advised-3"].iter().any(|name| asks.some(name).is_some()));
    assert!(whole(&sample("opened")).is_empty());

    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    EVERY.iter().find(|(known, _)| *known == "needs-you").unwrap().1.fill(&files).unwrap();
    let (nothing, now) = (Opened::default(), Now::default());
    let with = |held: Option<&str>| whole(&Shown::of(&files, &by(&nothing, held, Place::Here, &now), &mut Vec::new()));
    assert!(with(Some("")).is_empty(), "none was there when they began to write");
    let last = needs.questions.last().unwrap().id.clone();
    assert_eq!(with(Some(&last)), [last.clone()]);
    let opened = Opened { quest: Some(last.clone()), ..Opened::default() };
    assert_eq!(whole(&Shown::of(&files, &by(&opened, None, Place::Here, &now), &mut Vec::new())), [last]);
}

/// Who waits for another change of the app is not at work, and the page says for whom.
#[test]
fn who_waits_for_another_is_not_at_work() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let sample = EVERY.iter().find(|(known, _)| *known == "one").unwrap().1;
    sample.fill(&files).unwrap();
    let mut now = sample.now(&files, 0);
    let going = |now: &Now| Shown::of(&files, &by(&Opened::default(), None, Place::Here, now), &mut Vec::new()).going.remove(0);
    assert_eq!((&*going(&now).words("state"), going(&now).some("note").is_none()), ("working", true));
    now.waits("Waits for the chat with ada, which changes the app now");
    assert_eq!((&*going(&now).words("state"), &*going(&now).words("note")), ("waiting", "Waits for the chat with ada, which changes the app now"));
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
    let shown = Shown::of(&files, &by(&Opened::default(), None, Place::Elsewhere, &old), &mut Vec::new());
    assert!(said(&shown, "stand").unwrap().contains("not known"));
    assert!(!shown.going.iter().any(|one| &*one.words("state") == "working"));
}

#[test]
fn an_open_loop_has_its_items_and_how_it_went_and_one_that_is_done_its_three_depths() {
    let team = sample("team-opened");
    let signs: Vec<String> = team.items.iter().map(|one| one.words("sign").to_string()).collect();
    assert_eq!(signs, ["good", "good", "good", "good", "now", "next"]);
    assert!(team.items[4].words("last").starts_with("preview.look") && team.items[0].words("seen").starts_with("Seen by the tester"));
    assert!(team.went.len() > 5 && team.went[0].some("heading").is_some() && team.went[1].some("heading").is_none());
    assert_eq!(team.going.len(), 2, "the open one stands above the others, not twice");
    // Two sentences say what came of it, half a page how, and all that is kept has every step.
    use dry_core::ui::word;
    let has = |name: &str, words: dry_core::ui::Word| sample(name).told.iter().flat_map(|one| &one.values).any(|(_, said)| said == dry_core::ui::LANGUAGES[0].say(words));
    assert!(!has("nutshell", word::QUESTS_PROVED) && has("dive", word::QUESTS_PROVED));
    assert!(!has("dive", word::QUESTS_DECIDED) && has("deep-dive", word::QUESTS_DECIDED));
    let done = sample("done");
    assert!(done.done[0].words("nutshell").ends_with("the page turns green."), "all of it, and no name of an item");
    assert_eq!(&*done.done[0].words("seen"), "good: 2 of 2 seen");
}

#[test]
fn what_the_person_said_to_an_open_loop_stands_there_with_what_became_of_it() {
    let shown = sample("guided");
    // Only what is made can be sent back, and each box is of its quest too: `1.1` is in every one.
    let backs: Vec<bool> = shown.items.iter().map(|one| one.some("send-back").is_some()).collect();
    assert_eq!(backs, [true, true, true, true, true, false]);
    assert!(shown.items.iter().all(|one| one.id == format!("make-me-a-habit-tracker/{}", one.words("item"))));
    assert!(shown.items[4].words("helper").starts_with("The week tester is a tester, made for this quest. It was told: A week begins on Monday") && shown.items[0].some("helper").is_none());
    let went = |what: &str| shown.went.iter().find(|one| one.words("what").contains(what)).unwrap_or_else(|| panic!("{what}: {:?}", shown.went)).words("how").to_string();
    assert!(went("“Let the week begin on Monday, please.”").contains("is tried again: whether the seven marks"));
    assert!(went("“And no reminders.”").contains("has not seen to it yet"));
    assert!(shown.opened[0].some("say").is_some());
    // One sent back after its end is among those that go on, with its items as they became.
    let shown = sample("sent-back");
    assert!(shown.told.is_empty() && shown.done.len() == 1);
    assert!(shown.went.iter().any(|one| &*one.words("what") == "You sent “Green at the end” back: “The green hurts the eyes. A soft one.”"), "{:?}", shown.went);
    // Where nobody would hear it, there is no box.
    let elsewhere = sample("elsewhere");
    assert!(elsewhere.items.iter().chain(&elsewhere.opened).all(|one| one.some("send-back").is_none() && one.some("say").is_none()));
    // One that is done has its items under what is told, to be sent back.
    assert_eq!(sample("nutshell").items.iter().filter(|one| one.some("send-back").is_some()).count(), 2);
}

/// What the person said after "done when" was written stands with it, in the loop and in the two sentences.
#[test]
fn done_when_says_what_the_person_said_since() {
    let shown = sample("guided");
    assert!(shown.items[0].words("done-when").ends_with("\nYou said since, and that counts first: “Let the week begin on Monday, please. And no reminders.”"), "{}", shown.items[0].words("done-when"));
    assert!(!sample("team-opened").items[0].words("done-when").contains("You said since"));
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Write hello.txt.", &[]).unwrap().name;
    let item = chat::job::Item::new("hello.txt", &[1], "builder", &[], "it says: red, blue");
    let job = chat::job::start(&files, &name, "Write hello.txt.", vec![item], &[], &super::sample::roles()).unwrap().name;
    chat::job::change(&files, &job, |job| {
        job.hear("All in capitals.", "2026-12-24T10:00:00Z")?;
        job.begin(1)?;
        job.did(1, "builder", "Written.")?;
        job.is_told(1);
        job.right(1, "tester", "It is so.", &[engine::Called::new("terminal.run", "cat hello.txt", Ok("RED, BLUE".into()))])
    }).unwrap();
    let nutshell = chat::quest::depth::Record::listed(&files, &name).unwrap().nutshell();
    assert!(nutshell.ends_with("You said since: “All in capitals.”"), "{nutshell}");
}

/// Work that was let go of as the app closed goes on: nobody found anything wrong with it.
#[test]
fn what_was_begun_before_is_not_said_to_be_wrong() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Make a timer.", &[]).unwrap().name;
    let job = chat::job::start(&files, &name, "Make a timer.", vec![chat::job::Item::new("The timer", &[1], "builder", &[], "it rings")], &[], &super::sample::roles()).unwrap().name;
    quest::change(&files, &name, |quest| Ok(quest.turns.push(chat::quest::Turn { job: job.clone(), item: 1, role: "builder".into(), ..Default::default() }))).unwrap();
    let opened = Opened { quest: Some(name), ..Opened::default() };
    let first = || Shown::of(&files, &by(&opened, None, Place::Here, &Now::default()), &mut Vec::new());
    chat::job::change(&files, &job, |job| {
        job.begin(1)?;
        job.go_on()
    }).unwrap();
    let shown = first();
    let seen = |shown: &Shown| shown.items[0].words("seen").to_string();
    assert_eq!(seen(&shown), "It was begun, and goes on from what is there.");
    assert!(!shown.opened[0].words("steps").contains("again"), "{}", shown.opened[0].words("steps"));
    chat::job::change(&files, &job, |job| {
        job.begin(1)?;
        job.did(1, "builder", "made")?;
        job.wrong(1, "tester", "It has no page.", 2)
    }).unwrap();
    assert_eq!(seen(&first()), "Found wrong: It has no page.");
    assert!(first().opened[0].words("steps").contains("is made again"));
}

/// Work is never ended for its length, and no card asks about it: its line says it, beside the stop.
#[test]
fn the_line_of_what_has_gone_on_for_long_says_so() {
    use chat::quest::{By, Nudge, Turn, watch::Sign};
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let name = quest::give(&files, "Make a timer.", &[]).unwrap().name;
    let nudge = || Nudge { job: "j".into(), item: 1, is_trying: false, chat: "j.1.1".into(), sign: Sign::NothingMoves, fact: "40 calls were made".into(), what: "40".into(), did: "it was told".into(), by: By::Code, helped: None, round: 0, at: String::new() };
    quest::change(&files, &name, |quest| Ok(quest.turns.push(Turn { job: "j".into(), item: 1, chat: "j.1.1".into(), ..Turn::default() }))).unwrap();
    let note = || {
        let shown = plain(&files, &mut Vec::new());
        assert!(shown.questions.is_empty());
        shown.going[0].some("note").map(|note| note.to_string())
    };
    for _ in 0..2 {
        quest::change(&files, &name, |quest| Ok(quest.nudges.push(nudge()))).unwrap();
    }
    assert_eq!(note(), None);
    quest::change(&files, &name, |quest| Ok(quest.nudges.push(nudge()))).unwrap();
    assert!(note().unwrap().contains("120 calls"), "{:?}", note());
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
    assert_eq!(Opened::read(&store), Opened { quest: Some(name.clone()), depth: Depth::DeepDive, all: false });
    call("open_quest", json!({ "quest": name, "depth": "" })).unwrap();
    assert_eq!(Opened::read(&store).quest, None);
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

/// Not a check: it lays each sample in a state folder of its own under `DRY_SAMPLES`, light and dark, to
/// take pictures of (`dry --picture page.png super-agent 375`, from that folder).
#[test]
#[ignore = "makes folders to take pictures of: run by hand, with DRY_SAMPLES set"]
fn the_samples_are_laid_out_to_be_pictured() {
    let root = std::path::PathBuf::from(std::env::var("DRY_SAMPLES").expect("DRY_SAMPLES names an empty folder"));
    for (name, sample) in EVERY {
        for variation in ["light", "dark"] {
            let store = InAFolder::new(&root.join(format!("{name}-{variation}")).join(crate::state::FOLDER));
            let files = store.agents().unwrap();
            chat::save_settings(&files, &chat::Settings { base: "http://127.0.0.1:9/v1".into(), model: "local".into(), ..chat::Settings::default() }).unwrap();
            sample.fill(&files).unwrap();
            sample.opened().keep(&store).unwrap();
            Writes::default().keep(&sample.now(&files, 0).for_long(), &now::Place::of(&store));
            tools::call(&store, "set_preferences", json!({ "variation": variation })).unwrap();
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

#[gpui::test]
fn a_loop_is_opened_and_closed_with_the_keys_and_from_seven_on_each_is_a_line(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("dry-loops-{}", std::process::id()));
    std::fs::create_dir_all(root.join("few")).unwrap();
    std::fs::create_dir_all(root.join("many")).unwrap();
    let cards = |cx: &mut VisualTestContext| boxes(cx).iter().filter(|(id, _)| id.ends_with("(card)") && !id.contains("/6/")).count();
    let few = window(&root.join("few"), "three", cx);
    assert_eq!(cards(few), 3 + 1, "each loop, and what was off with one");
    let open = || Opened::read(crate::state::open(&root.join("few")).unwrap().as_ref()).quest;
    let (_, line) = boxes(few).into_iter().find(|(id, _)| id.contains("make-the-dark-look") && id.ends_with("its name")).unwrap();
    few.simulate_click(line.center(), gpui::Modifiers::default());
    few.run_until_parked();
    assert_eq!(open().as_deref(), Some("make-the-dark-look"));
    few.simulate_keystrokes("escape");
    few.run_until_parked();
    assert_eq!(open(), None);
    let many = window(&root.join("many"), "thirty", cx);
    let lines = boxes(many).iter().filter(|(id, _)| id.ends_with("its words") && id.contains("/content/7/")).count();
    assert!((9..15).contains(&lines), "{lines} lines, the rest behind a button");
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
        tools::call(crate::state::open(&root).unwrap().as_ref(), "open_quest", json!({ "quest": quest, "depth": "nutshell" })).unwrap();
        cx.update(|_, cx| crate::reload(cx).unwrap());
        cx.run_until_parked();
    };
    let cx = window(&root, "three", cx);
    cx.simulate_resize(gpui::size(gpui::px(1120.), gpui::px(4000.)));
    let files = InAFolder::new(&root).agents().unwrap();
    let (tracker, warm) = ("make-me-a-habit-tracker", "make-the-dark-look");
    // (The last on the page: the one at the foot.)
    let foot = |cx: &mut VisualTestContext| boxes(cx).into_iter().filter(|(id, _)| id.ends_with("(questbox)")).max_by(|one, other| one.1.top().partial_cmp(&other.1.top()).unwrap()).unwrap().1;
    let types = |words: &str, cx: &mut VisualTestContext| {
        let at = foot(cx);
        cx.simulate_click(gpui::point(at.left() + gpui::px(40.), at.top() + gpui::px(12.)), gpui::Modifiers::default());
        cx.simulate_input(words);
        cx.run_until_parked();
    };
    let said = |name: &str| quest::jobs(&files, name).unwrap().iter().flat_map(|job| job.said.iter().filter(|one| one.at.is_some()).map(|one| one.words.clone()).collect::<Vec<_>>()).collect::<Vec<_>>();
    open(tracker, cx);
    types("No prices", cx);
    open(warm, cx);
    types("Browner", cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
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
    let of = |records: &[dry_core::Record], id: &str, name: &str| records.iter().find(|record| record.id.starts_with(id)).and_then(|record| record.some(name).map(|words| words.to_string())).unwrap_or_default();
    let shown = sample("rounds");
    assert_eq!(of(&shown.going, "make-the-shop", "steps"), "good: A way to measure it: ms for 1000 orders\nnow: The page answers in half a second\nkept: 1480: before\nkept: 980: 1\naside: 1010: 2\nbest: 690: 3\naside: 1010: 4\ngoing: : 5\nwanted: 500:");
    assert_eq!(of(&shown.going, "make-the-shop", "rounds"), "ms for 1000 orders: 690 at best, 1480 before, 500 wanted");
    assert!(of(&shown.going, "make-the-shop", "doing").contains("round 5 · the builder makes it"));
    // The best has its tick once somebody tried it, and the way it was measured cannot be sent back then.
    let shown = sample("rounds-seen");
    let second = |name: &str| of(&shown.items[1..], "make-the-shop", name);
    assert!(second("bars").contains("seen: 470: 4") && !second("bars").contains("going") && !second("send-back").is_empty(), "{}", second("bars"));
    assert_eq!(of(&shown.items[..1], "make-the-shop", "send-back"), "");
    assert!(shown.went.iter().any(|record| record.some("what").is_some_and(|what| what.ends_with("round 2: 1010"))));
}

/// Each part has its own sign and who has it; one in the folder is no copy; and why they go in turn is said.
#[test]
fn parts_stand_beside_each_other_each_with_its_own_sign_and_who_has_it() {
    let shown = sample("parts");
    let site = shown.going.iter().find(|one| one.id.starts_with("make-a-small-site")).unwrap();
    assert_eq!(&*site.words("steps"), "good: What all pages share\ngood beside: The front page\nwaits copy: The week's breads\tthe builder makes it · 2 min\nnow copy: The order form\tthe tester tries it · 2 min\nnext: The whole site");
    assert_eq!((&*site.words("doing"), &*site.words("state")), ("2 of 5 · 2 side by side", "working"));
    let shown = sample("parts-opened");
    assert_eq!(&*shown.items[3].words("who"), "1.4 · own copy · the tester tries it · 2 min");
    assert_eq!((&*shown.items[1].words("sign"), &*shown.items[2].words("sign")), ("good beside", "waits copy"));
    assert_eq!(&*shown.items[1].words("who"), "1.2", "it is in the folder");
    assert!(shown.went.iter().any(|one| &*one.words("what") == "“The front page” came into the folder" && one.words("how").ends_with("index.html")));
    let shown = sample("parts-in-turn");
    assert_eq!(&*shown.opened[0].words("note"), "One after another: the model answers one at a time.");
}

/// A yes that one of them waits for is that one's alone: the other is at work, and so is the quest.
#[test]
fn a_question_to_one_part_leaves_the_others_at_work() {
    let files: Arc<dyn Files> = Arc::new(Markdown::new(Arc::new(Memory::default())));
    let sample = EVERY.iter().find(|(known, _)| *known == "parts").unwrap().1;
    sample.fill(&files).unwrap();
    let now = sample.now(&files, 0);
    let name = "make-a-small-site-for";
    let steps = |item: usize| {
        let question = asks::of_work(&files, name, Some((format!("{name}-1"), item)), run("npm install vite")).unwrap();
        assert_eq!(question.why, format!("The {} needs it for \"{}\".", if item == 4 { "tester" } else { "builder" }, if item == 4 { "The order form" } else { "The week's breads" }));
        quest::change(&files, name, |quest| Ok(quest.questions = vec![question])).unwrap();
        let shown = Shown::of(&files, &by(&Opened::default(), None, Place::Here, &now), &mut Vec::new());
        let site = shown.going.iter().find(|one| one.id == name).unwrap();
        (site.words("state").to_string(), site.words("steps").contains("now copy: The order form"))
    };
    assert_eq!(steps(3), ("working".to_string(), true));
    assert_eq!(steps(4), ("needs-you".to_string(), false));
}
