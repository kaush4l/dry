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
    at_page(files, name, None, say)
}

/// The same with a page of its details.
fn at_page(files: &Arc<dyn Files>, name: &str, page: Option<&str>, say: &'static Language) -> Shown {
    let side = if page.is_some() { Side::Details } else { Side::Short };
    let (opened, now) = (Opened { quest: Some(name.to_string()), side, page: page.map(str::to_string), ..Opened::default() }, Now::default());
    shown::of(files, &By { say, ..by(&opened, None, Place::Here, &now) }, &mut Vec::new())
}

/// What happened in it, of its last page: each line's sign, what, and how.
fn went(files: &Arc<dyn Files>, name: &str, say: &'static Language) -> Vec<(String, String, String)> {
    let lines = at_page(files, name, Some("about"), say).open.lines;
    let of = |line: &dry_core::Record| (line.words("sign").to_string(), line.words("event").to_string(), line.words("quiet").to_string());
    lines.iter().filter(|line| line.some("event").is_some()).map(of).collect()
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
    let went = went(&files, &name, ENGLISH);
    for (_, sign, words) in ways {
        let (is, ..) = went.iter().find(|(.., how)| how.ends_with(&format!("tester: {words}"))).unwrap_or_else(|| panic!("{words}: {went:?}"));
        assert_eq!(is, sign, "{words}");
    }
}

/// What else who makes it was told is no fault of the item's.
#[test]
fn only_what_was_found_wrong_or_sent_back_is_made_again() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    let stands = || {
        let shown = opened_in(&files, &name, ENGLISH);
        (shown.going[0].some("why").map(|why| why.to_string()), shown.going[0].words("steps").lines().next().unwrap().to_string())
    };
    job::change(&files, &job, |job| job.stop()).unwrap();
    job::change(&files, &job, |job| {
        job.go_on()?;
        job.begin(1)
    })
    .unwrap();
    assert_eq!(job::job(&files, &job).unwrap().items[0].told.len(), 1, "it was told that it was begun before");
    assert_eq!(stands(), (None, "waits: builder".to_string()));
    job::change(&files, &job, |job| {
        job.did(1, "builder", "made")?;
        job.wrong(1, "tester", "it does not ring", 2)?;
        job.hand_over(1, job::Hand::default(), "go on with timer.html")?;
        job.begin(1)
    })
    .unwrap();
    assert_eq!(stands(), (Some("Found wrong: it does not ring".to_string()), "waits: builder".to_string()));
}

#[test]
fn what_was_off_says_what_was_done_about_it_and_not_that_it_was_told() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    nudge(&files, &name, &job, Sign::SameError, "no such file", How::GivenUp.with("A fact of no such file."));
    let line = went(&files, &name, ENGLISH).into_iter().find(|(_, what, _)| what.contains("was off")).unwrap();
    assert_eq!(line.1, "“The timer” was off");
    assert!(line.2.ends_with("After each change the same error came again: no such file · it was given up"), "{line:?}");
    let did = || beside(&opened_in(&files, &name, ENGLISH));
    assert!(did().contains("It was given up"), "{}", did());
    nudge(&files, &name, &job, Sign::SameError, "no such file", How::Told.with("A fact of no such file. Read the error first."));
    assert!(did().contains("It was told: Read the error first."), "{}", did());
}

/// What the person said is theirs: a tick would say that somebody saw to it, and found it good.
#[test]
fn the_person_s_own_words_have_a_sign_of_their_own() {
    let files = in_a_store();
    let (name, job) = at_work(&files);
    let question = asks::Question::asked("Red or blue?", "You did not say.", vec![("Red".into(), String::new()), ("Blue".into(), String::new())]);
    quest::change(&files, &name, |quest| Ok(quest.questions.push(answered(question, 1)))).unwrap();
    job::change(&files, &job, |job| job.hear("And a bell.", "2026-12-24T10:01:00Z")).unwrap();
    let went = went(&files, &name, ENGLISH);
    for what in ["You gave it", "You were asked: Red or blue?", "You said: “And a bell.”"] {
        let (sign, ..) = went.iter().find(|(_, is, _)| is == what).unwrap_or_else(|| panic!("{what}: {went:?}"));
        assert_eq!(sign, "said", "{what}");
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
    assert_eq!(ask(&[3, 4]), "Meanwhile this task waits. Others go on.");
}

/// Whatever the code itself says is in the app's language; the call, the error and the file are as they were.
#[test]
fn in_another_language_no_sentence_of_the_code_s_is_left_in_english() {
    let spanish = &LANGUAGES[1];
    let files = in_a_store();
    let (name, job) = at_work(&files);
    // Every page there is of it, with the map's own place, but for what it asks: a command is as it was.
    let all = || {
        let pages = [None, Some("steps"), Some("files"), Some("judged"), Some("about")].map(|page| {
            let shown = at_page(&files, &name, page, spanish);
            format!("{}\n{}", beside(&shown), shown.going[0].words("spoken"))
        });
        pages.join("\n")
    };
    let is_english = |words: &str| [" is ", " was ", " the ", " it ", "builder", "tester", "designer", "stopped", "handed", "Yes", "May this", "goes on", "fact"].iter().any(|one| words.contains(one));
    for sign in [Sign::SameResult, Sign::SameError, Sign::MoreThanOne, Sign::NothingMoves, Sign::Outside, Sign::OnlySaid, Sign::Full, Sign::NoAnswer] {
        nudge(&files, &name, &job, sign, "x7", How::Told.with("A fact of x7. 8"));
        let words = all();
        assert!(words.contains("x7") && !is_english(&words), "{sign:?}: {words}");
        quest::change(&files, &name, |quest| Ok(quest.nudges.clear())).unwrap();
    }
    let question = asks::of_work(&files, &name, Some((job.clone(), 1)), run("ls")).unwrap();
    quest::change(&files, &name, |quest| Ok(quest.questions.push(answered(question, 0)))).unwrap();
    let alone = [How::HandedIn, How::Right, How::Wrong, How::CannotBeTried, How::Stopped, How::Closed, How::BrokeOff, How::Decided, How::NewMember, How::Again, How::TakenBack].map(|how| how.with(""));
    let more = [How::Said, How::Split, How::Asked, How::GivenUp, How::Decided].map(|how| how.with("8"));
    for how in alone.into_iter().chain(more).chain([How::Role.goes_on("designer", "8"), How::Model.goes_on("m", "8")]) {
        turn(&files, &name, &job, true, Some(&how));
        let words = all();
        assert!(!is_english(&words), "{how}: {words}");
        quest::change(&files, &name, |quest| Ok(drop(quest.turns.pop()))).unwrap();
    }
    // Why it is stuck is the sign's too, on its item and in the question.
    nudge(&files, &name, &job, Sign::NoAnswer, "x7", How::Asked.with("8"));
    job::change(&files, &job, |job| job.gave_up(1, "builder", "A fact of x7.")).unwrap();
    quest::change(&files, &name, |quest| Ok(quest.questions.push(asks::Question::stuck(&job, 1, "The timer", "A fact of x7.")))).unwrap();
    let (seen, why) = (all(), opened_in(&files, &name, spanish).questions[0].words("why").to_string());
    assert!([&seen, &why].iter().all(|words| words.contains("x7") && !is_english(words)), "{seen} / {why}");
}
