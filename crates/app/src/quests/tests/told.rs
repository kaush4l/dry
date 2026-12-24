//! What the page says of a loop: with the engine's own words in the record, in the app's language, and with the sign
//! that each of them means.

use chat::job;
use chat::quest::how::How;
use chat::quest::watch::Sign;
use dry_core::ui::{LANGUAGES, Language};

use super::*;

const AT: &str = "2026-12-24T10:00:00Z";
const ENGLISH: &Language = &LANGUAGES[0];

fn in_a_store() -> Arc<dyn Files> {
    Arc::new(Markdown::new(Arc::new(Memory::default())))
}

/// This quest opened, in this language, with nobody answered at this moment.
fn opened_in(files: &Arc<dyn Files>, name: &str, say: &'static Language) -> Shown {
    let (opened, now) = (Opened { quest: Some(name.to_string()), ..Opened::default() }, Now::default());
    Shown::of(files, &By { say, ..by(&opened, None, Place::Here, &now) }, &mut Vec::new())
}

/// A quest of one item, at work: its name, and its job's.
fn at_work(files: &Arc<dyn Files>) -> (String, String) {
    let name = quest::give(files, "Make a timer.", &[]).unwrap().name;
    let items = vec![job::Item::new("The timer", &[1], "builder", &[], "it rings")];
    let job = job::start(files, &name, "Make a timer.", items, &[], &crate::quests::sample::roles()).unwrap().name;
    job::change(files, &job, |job| job.begin(1)).unwrap();
    turn(files, &name, &job, false, None);
    (name, job)
}

fn turn(files: &Arc<dyn Files>, name: &str, job: &str, is_trying: bool, came: Option<&str>) {
    let role = if is_trying { "tester" } else { "builder" };
    let turn = quest::Turn { job: job.into(), item: 1, is_trying, role: role.into(), ended: came.map(|_| AT.into()), came: came.unwrap_or_default().into(), ..quest::Turn::default() };
    quest::change(files, name, |quest| Ok(quest.turns.push(turn))).unwrap();
}

/// Something was off with it: `A fact of …` as the watching says it.
fn nudge(files: &Arc<dyn Files>, name: &str, job: &str, sign: Sign, what: &str, did: String) {
    let nudge = quest::Nudge { job: job.into(), item: 1, is_trying: false, chat: String::new(), sign, fact: format!("A fact of {what}."), what: what.into(), did, by: quest::By::Code, helped: None, round: 0, at: AT.into() };
    quest::change(files, name, |quest| Ok(quest.nudges.push(nudge))).unwrap();
}

fn answered(question: asks::Question, with: usize) -> asks::Question {
    asks::Question { answered: Some(asks::Answered { with: Some(with), at: AT.into() }), ..question }
}

/// A tick is for what somebody found right, and the arrow for what they found wrong: not for one that was stopped.
#[test]
fn each_way_a_trial_ends_has_the_sign_that_the_engine_s_own_words_mean() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    let ways = [
        (How::Right, "good", "said it is right"),
        (How::Wrong, "again", "said it is wrong"),
        (How::CannotBeTried, "untried", "said it cannot be tried"),
        (How::Stopped, "next", "stopped by you"),
        (How::Closed, "next", "the app was closed"),
    ];
    ways.iter().for_each(|(how, ..)| turn(&files, &name, &job, true, Some(&how.with(""))));
    let shown = opened_in(&files, &name, ENGLISH);
    for (_, sign, words) in ways {
        let line = shown.went.iter().find(|one| one.words("how").ends_with(&format!("tester: {words}"))).unwrap_or_else(|| panic!("{words}: {:?}", shown.went));
        assert_eq!(&*line.words("sign"), sign, "{words}");
    }
    let of_the_sample: Vec<String> = sample("team-opened").went.iter().filter(|one| one.words("what").ends_with("was tried")).map(|one| one.words("sign").to_string()).collect();
    assert!(of_the_sample.len() > 2 && of_the_sample.iter().all(|sign| sign == "good"), "{of_the_sample:?}");
}

/// What else who makes it was told is no fault of the item's.
#[test]
fn only_what_was_found_wrong_or_sent_back_is_made_again() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    let stands = || {
        let shown = opened_in(&files, &name, ENGLISH);
        (shown.items[0].some("seen").map(|seen| seen.to_string()), shown.opened[0].words("steps").lines().next().unwrap().to_string())
    };
    job::change(&files, &job, |job| job.stop()).unwrap();
    job::change(&files, &job, |job| {
        job.go_on()?;
        job.begin(1)
    })
    .unwrap();
    assert_eq!(job::job(&files, &job).unwrap().items[0].told.len(), 1, "it was told that it was begun before");
    assert_eq!(stands(), (Some("It was begun, and goes on from what is there.".to_string()), "waits: is made".to_string()));
    job::change(&files, &job, |job| {
        job.did(1, "builder", "made")?;
        job.wrong(1, "tester", "it does not ring", 2)?;
        job.hand_over(1, job::Hand::default(), "go on with timer.html")?;
        job.begin(1)
    })
    .unwrap();
    assert_eq!(stands(), (Some("Found wrong: it does not ring".to_string()), "waits: is made again".to_string()));
}

#[test]
fn what_was_off_says_what_was_done_about_it_and_not_that_it_was_told() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    nudge(&files, &name, &job, Sign::SameError, "no such file", How::GivenUp.with("A fact of no such file."));
    let shown = opened_in(&files, &name, ENGLISH);
    let line = shown.went.iter().find(|one| one.words("what").contains("was off")).unwrap();
    assert_eq!(&*line.words("what"), "“The timer” was off");
    assert!(line.words("how").ends_with("After each change the same error came again: no such file · it was given up"), "{line:?}");
    assert_eq!(&*shown.items[0].words("off-did"), "It was given up");
    nudge(&files, &name, &job, Sign::SameError, "no such file", How::Told.with("A fact of no such file. Read the error first."));
    assert_eq!(&*opened_in(&files, &name, ENGLISH).items[0].words("off-did"), "It was told: Read the error first.");
}

/// What the person said is theirs: a tick would say that somebody saw to it, and found it good.
#[test]
fn the_person_s_own_words_have_a_sign_of_their_own() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    let question = asks::Question::asked("Red or blue?", "You did not say.", vec![("Red".into(), String::new()), ("Blue".into(), String::new())]);
    quest::change(&files, &name, |quest| Ok(quest.questions.push(answered(question, 1)))).unwrap();
    job::change(&files, &job, |job| job.hear("And a bell.", "2026-12-24T10:01:00Z")).unwrap();
    let shown = opened_in(&files, &name, ENGLISH);
    for what in ["You gave it", "You were asked: Red or blue?", "You said: “And a bell.”"] {
        let line = shown.went.iter().find(|one| &*one.words("what") == what).unwrap_or_else(|| panic!("{what}: {:?}", shown.went));
        assert_eq!(&*line.words("sign"), "said", "{what}");
    }
}

/// While one part waits for a yes its card says what goes on, where something does.
#[test]
fn a_question_of_one_part_says_which_other_goes_on_meanwhile() {
    let files = in_a_store();
    EVERY.iter().find(|(known, _)| *known == "parts").unwrap().1.fill(&files).unwrap();
    let name = "make-a-small-site-for";
    let ask = |items: &[usize]| {
        let of = |item: &usize| asks::of_work(&files, name, Some((format!("{name}-1"), *item)), run("npm install vite")).unwrap();
        quest::change(&files, name, |quest| Ok(quest.questions = items.iter().map(of).collect())).unwrap();
        opened_in(&files, name, ENGLISH).questions[0].words("meanwhile").to_string()
    };
    assert_eq!(ask(&[3]), "Meanwhile the work goes on with “The order form”.");
    assert_eq!(ask(&[3, 4]), "Meanwhile this quest waits. Others go on.");
}

/// Whatever the code itself says is in the app's language; the call, the error and the file are as they were.
#[test]
fn in_another_language_no_sentence_of_the_code_s_is_left_in_english() {
    let spanish = &LANGUAGES[1];
    let files = in_a_store();
    let (name, job) = at_work(&files);
    let went = |shown: &Shown| shown.went.iter().map(|one| format!("{} | {}", one.words("what"), one.words("how"))).collect::<Vec<_>>().join("\n");
    let is_english = |words: &str| [" is ", " was ", " the ", " it ", "builder", "tester", "designer", "stopped", "handed", "Yes", "May this", "goes on", "fact"].iter().any(|one| words.contains(one));
    for sign in [Sign::SameResult, Sign::SameError, Sign::MoreThanOne, Sign::NothingMoves, Sign::Outside, Sign::OnlySaid, Sign::Full, Sign::NoAnswer] {
        nudge(&files, &name, &job, sign, "x7", How::Told.with("A fact of x7. 8"));
        let shown = opened_in(&files, &name, spanish);
        let (off, who) = (shown.items[0].words("off-why").to_string(), shown.items[0].words("who").to_string());
        assert!(off.contains("x7") && !is_english(&off) && !is_english(&who) && !is_english(&went(&shown)), "{sign:?}: {off} / {who} / {}", went(&shown));
        quest::change(&files, &name, |quest| Ok(quest.nudges.clear())).unwrap();
    }
    let question = asks::of_work(&files, &name, Some((job.clone(), 1)), run("ls")).unwrap();
    quest::change(&files, &name, |quest| Ok(quest.questions.push(answered(question, 0)))).unwrap();
    let alone = [How::HandedIn, How::Right, How::Wrong, How::CannotBeTried, How::Stopped, How::Closed, How::BrokeOff, How::Decided, How::NewMember, How::Again, How::TakenBack].map(|how| how.with(""));
    let more = [How::Said, How::Split, How::Asked, How::GivenUp].map(|how| how.with("8"));
    for how in alone.into_iter().chain(more).chain([How::Role.goes_on("designer", "8"), How::Model.goes_on("m", "8")]) {
        turn(&files, &name, &job, true, Some(&how));
        let words = went(&opened_in(&files, &name, spanish));
        assert!(!is_english(&words), "{how}: {words}");
        quest::change(&files, &name, |quest| Ok(drop(quest.turns.pop()))).unwrap();
    }
    // Why it is stuck is the sign's too, on its item and in the question.
    nudge(&files, &name, &job, Sign::NoAnswer, "x7", How::Asked.with("8"));
    job::change(&files, &job, |job| job.gave_up(1, "builder", "A fact of x7.")).unwrap();
    quest::change(&files, &name, |quest| Ok(quest.questions.push(asks::Question::stuck(&job, 1, "The timer", "A fact of x7.")))).unwrap();
    let shown = opened_in(&files, &name, spanish);
    let (seen, why) = (shown.items[0].words("seen"), shown.questions[0].words("why"));
    assert!([&seen, &why].iter().all(|words| words.contains("x7") && !is_english(words)), "{seen} / {why}");
}

/// On a phone nothing opens the rest of the page's sentence, or of the open loop's line: they have two lines there,
/// also while they fill only one, so that nothing under them moves when who works begins to wait.
#[gpui::test]
fn on_a_phone_the_page_s_sentence_and_the_open_loop_s_line_have_two_lines(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("dry-loop-phone-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let cx = window(&root, "team-opened", cx);
    let open = "make-me-a-habit-tracker";
    tools::call(crate::state::open(&root).unwrap().as_ref(), "open_quest", json!({ "quest": open, "depth": "nutshell" })).unwrap();
    cx.update(|_, cx| crate::reload(cx).unwrap());
    let heights = |width: f32, cx: &mut VisualTestContext| {
        cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(4000.)));
        cx.run_until_parked();
        let boxes = boxes(cx);
        let first = |is_it: &dyn Fn(&str) -> bool| boxes.iter().find(|(id, _)| id.contains("/content/") && is_it(id)).map(|(_, at)| f32::from(at.size.height)).unwrap();
        [first(&|id| id.contains("loops-said") && id.ends_with("(label)")), first(&|id| id.contains(open) && id.ends_with("its words"))]
    };
    let (wide, narrow) = (heights(1120., cx), heights(375., cx));
    assert!(narrow[0] > wide[0] * 1.4 && narrow[1] > wide[1] * 1.5, "{wide:?} {narrow:?}");
    let _ = std::fs::remove_dir_all(&root);
}
