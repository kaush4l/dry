//! tests.rs: two who would change the app one after the other, with a state folder of the test's own.

use std::path::PathBuf;
use std::sync::Arc;

use chat::job::{self, Item, State};
use chat::quest::{self, Turn as Work};
use chat::{Request, Stop, Wish};
use gpui::{Task, TestAppContext};
use serde_json::{Value, json};

use super::*;
use crate::StateSource;
use crate::desk::{self, Question};

struct Trial {
    root: PathBuf,
    files: Arc<dyn engine::Store>,
}

impl Drop for Trial {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// How the person answers what is asked.
#[derive(Clone)]
enum Says {
    Yes,
    Nothing,
    /// Yes to as many as this has by now, and what was asked.
    By(Arc<Mutex<(usize, Vec<Question>)>>),
}

impl Says {
    async fn to(&self, question: Question, cx: &mut AsyncApp) -> bool {
        let Says::By(answers) = self else {
            return if matches!(self, Says::Yes) { true } else { std::future::pending().await };
        };
        answers.lock().unwrap().1.push(question);
        let n = answers.lock().unwrap().1.len();
        while answers.lock().unwrap().0 < n {
            cx.background_executor().timer(LOOK).await;
        }
        true
    }
}

type Heard = Task<Result<String, String>>;

/// What was heard by now. One who still waits would hold up the test for ever.
async fn now(heard: Heard) -> Result<String, String> {
    assert!(heard.is_ready(), "it waits still");
    heard.await
}

impl Trial {
    fn new(name: &str, cx: &mut TestAppContext) -> Trial {
        cx.executor().allow_parking();
        let root = std::env::temp_dir().join(format!("dry-turn-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(StateSource::Folder(root.clone()));
        });
        let files = cx.update(|cx| crate::with_store(cx, |store| store.agents())).unwrap().unwrap();
        Trial { root, files }
    }

    /// A quest whose first item is worked on in this window.
    fn quest(&self, wants: &str) -> (Who, Stop) {
        let name = quest::give(&self.files, wants, &[]).unwrap().name;
        let items = vec![Item::new("Make the page", &[1], "designer", &[], "it is there")];
        let job = job::start(&self.files, &name, wants, items, &[], &quests::sample::roles()).unwrap().name;
        quest::change(&self.files, &name, |quest| Ok(quest.turns.push(Work { job: job.clone(), item: 1, ..Work::default() }))).unwrap();
        (Who::Quest { item: Some((job, 1)), name: name.clone() }, quests::works_on_it_in_a_test(&name))
    }

    /// The chat of this agent has a request that runs.
    fn chat(&self, agent: &str, cx: &mut TestAppContext) -> Who {
        Who::Chat { agent: agent.into(), request: cx.update(|cx| ink::begins(&self.files, agent, cx)) }
    }

    /// The request of this chat ends.
    fn ends(who: &Who, cx: &mut TestAppContext) {
        let Who::Chat { request, .. } = who else { panic!("no chat: {who:?}") };
        cx.update(|cx| ink::ends(*request, cx));
    }

    fn closes(&self, who: &Who, state: State) {
        let Who::Quest { item: Some((job, n)), .. } = who else { panic!("no item: {who:?}") };
        job::change(&self.files, job, |job| Ok(job.items[n - 1].state = state)).unwrap();
    }

    /// What `who` hears of a page they make or change.
    fn writes(&self, who: &Who, is_new: bool, name: &str, words: &str, says: Says, cx: &mut TestAppContext) -> Heard {
        let (kind, name, text) = ("page".to_string(), name.to_string(), format!("A page.\n\n## content\n- label: {words}\n"));
        let wish = if is_new { Wish::Create { kind, name, text } } else { Wish::Update { kind, name, text } };
        Trial::wishes(who, wish, says, cx)
    }

    /// What `who` hears of what they wish.
    fn wishes(who: &Who, wish: Wish, says: Says, cx: &mut TestAppContext) -> Heard {
        let who = who.clone();
        let heard = cx.spawn(async move |mut cx| {
            let (desk, mut wishes) = chat::desk::desk();
            let tools = chat::desk::app(&desk);
            // (Asked by a tool, so that somebody waits for the answer.)
            let call = tools.parts.iter().find_map(|part| if let engine::Part::Tool(tool) = part && tool.name == "list" { Some(tool.call.clone()) } else { None }).unwrap();
            let _waits = call("");
            let Ok(Request { mut answer, .. }) = wishes.recv().await else { panic!("nothing was asked") };
            let ask = async |question: Question, cx: &mut AsyncApp| says.to(question, cx).await;
            desk::fulfil(&wish, &who, &mut answer, ask, None, &mut cx).await.map(|said| said.words)
        });
        cx.run_until_parked();
        heard
    }
}

/// Whoever waits looks again.
fn looks_again(cx: &mut TestAppContext) {
    cx.executor().advance_clock(LOOK);
    cx.run_until_parked();
}

fn english() -> &'static Language {
    Language::named("English").unwrap()
}

fn waits(who: &Who) -> Option<String> {
    let Who::Chat { request, .. } = who else { panic!("no chat: {who:?}") };
    chat_waits(*request, english())
}

#[gpui::test]
async fn the_chat_waits_for_the_item_that_changes_the_app_and_writes_over_nothing(cx: &mut TestAppContext) {
    let trial = Trial::new("waits", cx);
    let ((quest, _going), chat) = (trial.quest("Waits test"), trial.chat("turn-ada", cx));
    now(trial.writes(&quest, true, "notes", "One", Says::Yes, cx)).await.unwrap();
    // One of them wants the page that the quest goes on with, and then another page.
    let same = trial.writes(&chat, false, "notes", "Mine", Says::Yes, cx);
    let Who::Quest { name, .. } = &quest else { panic!() };
    assert_eq!(waits(&chat).unwrap(), format!("Waits for the quest {name}, which changes the app now"));
    now(trial.writes(&quest, false, "notes", "Two", Says::Yes, cx)).await.unwrap();
    looks_again(cx);
    assert!(!same.is_ready(), "the item is not closed yet");
    trial.closes(&quest, State::NotTried { by: "tester".into(), why: "a test".into() });
    looks_again(cx);
    let refused = now(same).await.unwrap_err();
    assert!(refused.contains(&format!("while this waited, the quest {name} changed the same thing")), "{refused}");
    assert_eq!(waits(&chat), None);
    // It is the chat's turn now: read again, it is changed, and nobody else changes the app meanwhile.
    now(trial.writes(&chat, false, "notes", "Mine", Says::Yes, cx)).await.unwrap();
    let (other, _going) = trial.quest("Waits test, the second");
    let another = trial.writes(&other, true, "plans", "Three", Says::Yes, cx);
    assert!(!another.is_ready());
    let Who::Quest { name, item: Some((job, n)) } = &other else { panic!() };
    assert_eq!(quest_waits(name, &key(job, *n), english()).unwrap(), "Waits for the chat with turn-ada, which changes the app now");
    assert_eq!(quest_waits(name, &key(job, n + 1), english()), None, "another item of it does not wait");
    Trial::ends(&chat, cx);
    looks_again(cx);
    assert!(now(another).await.unwrap().ends_with("(This waited until the chat with turn-ada was done changing the app.)"));
}

#[gpui::test]
async fn a_quest_that_is_stopped_or_an_item_that_is_stuck_lets_the_next_one_change_the_app(cx: &mut TestAppContext) {
    let trial = Trial::new("stopped", cx);
    let ((one, going), (two, _going)) = (trial.quest("Stopped test"), trial.quest("Stuck test"));
    now(trial.writes(&one, true, "one", "One", Says::Yes, cx)).await.unwrap();
    let next = trial.writes(&two, true, "two", "Two", Says::Yes, cx);
    assert!(!next.is_ready());
    going.now();
    looks_again(cx);
    now(next).await.unwrap();
    let chat = trial.chat("turn-bob", cx);
    let last = trial.writes(&chat, true, "three", "Three", Says::Yes, cx);
    assert!(!last.is_ready());
    trial.closes(&two, State::Stuck { why: "a test".into() });
    looks_again(cx);
    now(last).await.unwrap();
}

#[gpui::test]
async fn a_question_nobody_answers_holds_up_nobody(cx: &mut TestAppContext) {
    let trial = Trial::new("asks", cx);
    let ((quest, _going), chat) = (trial.quest("Asks test"), trial.chat("turn-cy", cx));
    let asked = trial.writes(&quest, true, "one", "One", Says::Nothing, cx);
    now(trial.writes(&chat, true, "two", "Two", Says::Yes, cx)).await.unwrap();
    assert!(!asked.is_ready());
}

#[gpui::test]
async fn one_who_is_stopped_while_they_wait_waits_no_more(cx: &mut TestAppContext) {
    let trial = Trial::new("let-go", cx);
    let ((quest, _going), chat) = (trial.quest("Let go test"), trial.chat("turn-di", cx));
    now(trial.writes(&quest, true, "one", "One", Says::Yes, cx)).await.unwrap();
    let waiting = trial.writes(&chat, true, "two", "Two", Says::Yes, cx);
    assert!(waits(&chat).is_some());
    drop(waiting);
    cx.run_until_parked();
    assert_eq!(waits(&chat), None);
}

/// Another program holds the lock of the same folder, and is closed: the system lets go of it.
#[gpui::test]
async fn another_window_that_changes_the_app_is_waited_for_until_it_is_closed(cx: &mut TestAppContext) {
    let trial = Trial::new("elsewhere", cx);
    let its = std::fs::File::create(trial.root.join(lock::FILE)).unwrap();
    its.try_lock().unwrap();
    let chat = trial.chat("turn-eve", cx);
    let waiting = trial.writes(&chat, true, "one", "One", Says::Yes, cx);
    assert_eq!(waits(&chat).unwrap(), "Waits for another window, which changes the app now");
    // (Before it is closed, for a program another test starts just now.)
    its.unlock().unwrap();
    drop(its);
    looks_again(cx);
    assert!(now(waiting).await.unwrap().contains("until another window of the app was done"));
    // And this window has it now, until its own turn is over.
    let its = std::fs::File::open(trial.root.join(lock::FILE)).unwrap();
    assert!(its.try_lock().is_err());
    Trial::ends(&chat, cx);
    cx.update(look);
    its.try_lock().unwrap();
}

fn page(words: &str) -> String {
    format!("A page.\n\n## content\n- label: {words}\n")
}

/// Whether another has to wait after `who` did this. It ends what `who` does.
async fn is_held_after(trial: &Trial, wish: Wish, cx: &mut TestAppContext) -> bool {
    let who = trial.chat("turn-fay", cx);
    let said = format!("{wish:?}");
    if let Err(why) = now(Trial::wishes(&who, wish, Says::Yes, cx)).await {
        panic!("{said}: {why}");
    }
    let (other, _going) = trial.quest("Held test");
    let waiting = Trial::wishes(&other, Wish::Set { address: "projects/dry#title".into(), value: Some(said) }, Says::Yes, cx);
    let is_held = !waiting.is_ready();
    Trial::ends(&who, cx);
    looks_again(cx);
    now(waiting).await.unwrap();
    trial.closes(&other, State::Stuck { why: "a test".into() });
    is_held
}

#[gpui::test]
async fn each_call_that_changes_the_app_takes_the_turn_by_whichever_way_and_what_is_only_shown_does_not(cx: &mut TestAppContext) {
    let trial = Trial::new("calls", cx);
    let call = |tool: &str, with: Value| Wish::Call { tool: tool.into(), with };
    let (kind, name) = ("page".to_string(), "notes".to_string());
    let changes = [
        Wish::Create { kind: kind.clone(), name: name.clone(), text: page("One") },
        Wish::Update { kind: kind.clone(), name: name.clone(), text: page("Two") },
        Wish::Set { address: "word/en#chat.send".into(), value: Some("Go".into()) },
        Wish::Delete { kind, name },
        call("save", json!({ "kind": "page", "name": "plans", "text": page("One") })),
        call("set", json!({ "address": "projects/dry#title", "value": "Mine" })),
        call("remove", json!({ "kind": "page", "name": "plans" })),
        call("save", json!({ "kind": "role", "name": "helper", "text": "does: helps\n---\nYou help." })),
        call("save_ui", json!({ "kind": "page", "name": "old", "text": page("One") })),
    ];
    for change in changes {
        let said = format!("{change:?}");
        assert!(is_held_after(&trial, change, cx).await, "{said}");
    }
    let looks = [Wish::List { kind: "page".into() }, call("read", json!({ "address": "page/home" })), call("set_preferences", json!({ "page": "home" })), call("set", json!({ "address": "preference/page", "value": "home" }))];
    for look in looks {
        let said = format!("{look:?}");
        assert!(!is_held_after(&trial, look, cx).await, "{said}");
    }
}

/// The person changes the same page themself while they are asked: so they are asked anew, and nobody waits for that.
#[gpui::test]
async fn a_question_that_is_asked_anew_holds_up_nobody_and_its_yes_takes_the_turn(cx: &mut TestAppContext) {
    let trial = Trial::new("anew", cx);
    let store = crate::store::Files::new(&trial.root);
    let mine = |title: &str| crate::tools::call(&store, "set", json!({ "address": "projects/dry#title", "value": title })).unwrap();
    let ((quest, _going), chat) = (trial.quest("Anew test"), trial.chat("turn-gus", cx));
    let answers = Arc::new(Mutex::new((0, Vec::new())));
    let asked = || answers.lock().unwrap().1.len();
    let set = |title: &str| Wish::Set { address: "projects/dry#title".into(), value: Some(title.into()) };
    let heard = Trial::wishes(&quest, set("Theirs"), Says::By(answers.clone()), cx);
    assert_eq!(asked(), 1);
    mine("Mine");
    answers.lock().unwrap().0 = 1;
    looks_again(cx);
    assert_eq!((asked(), heard.is_ready()), (2, false));
    // The second question is open, and another changes the app meanwhile.
    now(trial.writes(&chat, true, "two", "Two", Says::Yes, cx)).await.unwrap();
    answers.lock().unwrap().0 = 2;
    looks_again(cx);
    assert!(!heard.is_ready(), "the other's request goes on");
    Trial::ends(&chat, cx);
    looks_again(cx);
    assert!(now(heard).await.unwrap().contains("until the chat with turn-gus was done"));
    // It is theirs from that yes on.
    let chat = trial.chat("turn-gus", cx);
    let waiting = trial.writes(&chat, true, "three", "Three", Says::Yes, cx);
    assert!(!waiting.is_ready());
    trial.closes(&quest, State::Stuck { why: "a test".into() });
    looks_again(cx);
    now(waiting).await.unwrap();
}

/// What was asked about is so already, when the yes comes: nothing is changed, and the turn is the next one's.
#[gpui::test]
async fn a_yes_that_changes_nothing_any_more_lets_go_of_the_turn(cx: &mut TestAppContext) {
    let trial = Trial::new("nothing", cx);
    let ((quest, _going), chat) = (trial.quest("Nothing test"), trial.chat("turn-hal", cx));
    let answers = Arc::new(Mutex::new((0, Vec::new())));
    let set = Wish::Set { address: "projects/dry#title".into(), value: Some("Same".into()) };
    let heard = Trial::wishes(&quest, set, Says::By(answers.clone()), cx);
    crate::tools::call(&crate::store::Files::new(&trial.root), "set", json!({ "address": "projects/dry#title", "value": "Same" })).unwrap();
    answers.lock().unwrap().0 = 1;
    looks_again(cx);
    now(heard).await.unwrap();
    now(trial.writes(&chat, true, "two", "Two", Says::Yes, cx)).await.unwrap();
}

/// A page of so many lines, that has these words in line 10.
fn long(tenth: &str) -> String {
    let line = |n: usize| match n { 10 => format!("- label: {tenth}\n"), n => format!("- label: Line {n}\n") };
    format!("A page.\n\n## content\n{}", (4..=12).map(line).collect::<String>())
}

/// Only the first lines of a change are shown: what another changed further down counts all the same.
#[gpui::test]
async fn a_page_corrected_further_down_than_is_shown_is_not_written_over_by_who_waited(cx: &mut TestAppContext) {
    let trial = Trial::new("further-down", cx);
    let ((quest, _going), chat) = (trial.quest("Further down test"), trial.chat("turn-ivy", cx));
    let (kind, name) = ("page".to_string(), "notes".to_string());
    let writes = |text: String| Wish::Update { kind: kind.clone(), name: name.clone(), text };
    now(Trial::wishes(&quest, Wish::Create { kind: kind.clone(), name: name.clone(), text: long("Wrnog") }, Says::Yes, cx)).await.unwrap();
    // It rewrites every line, from what it read before.
    let rewritten = long("Row 10, wrnog").replace("Line", "Row");
    let waiting = Trial::wishes(&chat, writes(rewritten.clone()), Says::Yes, cx);
    now(Trial::wishes(&quest, writes(long("Right")), Says::Yes, cx)).await.unwrap();
    trial.closes(&quest, State::Stuck { why: "a test".into() });
    looks_again(cx);
    let refused = now(waiting).await.unwrap_err();
    assert!(refused.contains("changed the same thing") && refused.contains("read it again"), "{refused}");
    let store = crate::store::Files::new(&trial.root);
    assert_eq!(crate::kinds::read(&store, "page", "notes", None).unwrap().trim(), long("Right").trim());
    now(Trial::wishes(&chat, writes(long("Row 10, right").replace("Line", "Row")), Says::Yes, cx)).await.unwrap();
}

/// Two panes have a request each, of two agents and then of one: each is over by its own end.
#[gpui::test]
async fn a_request_in_another_pane_ends_nobody_elses_turn(cx: &mut TestAppContext) {
    let trial = Trial::new("panes", cx);
    for (n, other) in ["turn-kay", "turn-jo"].into_iter().enumerate() {
        let first = trial.chat("turn-jo", cx);
        now(trial.writes(&first, true, &format!("first-{n}"), "One", Says::Yes, cx)).await.unwrap();
        let second = trial.chat(other, cx);
        let waiting = trial.writes(&second, true, &format!("second-{n}"), "Two", Says::Yes, cx);
        looks_again(cx);
        assert!(!waiting.is_ready(), "{other}: the first request goes on");
        assert_eq!((waits(&first), waits(&second).unwrap()), (None, "Waits for the chat with turn-jo, which changes the app now".to_string()));
        // A third begins and ends meanwhile.
        let third = trial.chat("turn-lu", cx);
        Trial::ends(&third, cx);
        looks_again(cx);
        assert!(!waiting.is_ready(), "{other}: the first request goes on");
        Trial::ends(&first, cx);
        looks_again(cx);
        now(waiting).await.unwrap();
        assert_eq!(ink::at_work(&trial.files), [other]);
        Trial::ends(&second, cx);
    }
}

/// It is made, and nobody can try it before the person answers: whoever is next changes the app meanwhile. An answer takes
/// nothing back, since what is tried changes nothing.
#[gpui::test]
async fn an_item_that_waits_for_the_person_to_be_tried_holds_up_nobody(cx: &mut TestAppContext) {
    let trial = Trial::new("untried", cx);
    let made = || State::ToBeTried { did: "made".into() };
    let at = |second: u32| format!("2026-12-24T10:00:{second:02}Z");
    for is_answered in [false, true] {
        let ((quest, _going), chat) = (trial.quest("Untried test"), trial.chat("turn-max", cx));
        let Who::Quest { name, item: Some((job, n)) } = &quest else { panic!() };
        let asked = |second: u32, question: fn(&str, usize, &str, &str) -> asks::Question| {
            let answered = (second < 10 || is_answered).then(|| asks::Answered { with: Some(0), at: at(second + 1) });
            let question = asks::Question { at: at(second), answered, ..question(job, *n, "Make the page", "a test") };
            quest::change(&trial.files, name, |quest| Ok(quest.questions.push(question))).unwrap();
        };
        now(trial.writes(&quest, true, &format!("one-{is_answered}"), "One", Says::Yes, cx)).await.unwrap();
        let waiting = trial.writes(&chat, true, &format!("two-{is_answered}"), "Two", Says::Yes, cx);
        // (It was asked about before it was made, and that was answered.)
        asked(1, asks::Question::stuck);
        quest::change(&trial.files, name, |quest| Ok(quest.turns[0].ended = Some(at(10)))).unwrap();
        trial.closes(&quest, made());
        looks_again(cx);
        assert!(!waiting.is_ready(), "it is to be tried first");
        asked(11, asks::Question::untried);
        looks_again(cx);
        now(waiting).await.unwrap();
        Trial::ends(&chat, cx);
        trial.closes(&quest, State::Stuck { why: "a test".into() });
    }
}
