//! Whole runs of items side by side, with a made-up model that goes by what it is told and not by how often it was
//! asked: so the app may be closed at any moment, and begun again.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

use engine::inference::Asked;
use engine::{Inference, Picture};

use super::super::asks::{self, Question, Thing};
use super::super::go_on;
use super::super::work::Rest;
use super::super::work::tests::Run;
use super::*;
use crate::machine::{Known, Machines};

/// What who makes an item runs, by what the item is and all it was told.
type Makes = fn(&str, &str) -> String;

struct Player {
    makes: Makes,
    /// Whether Two has begun, where One is not done before that.
    two_began: Option<AtomicBool>,
}

/// So long One waits for Two, at the most: a copy may take its time on a busy computer.
const MOST_WAIT: Duration = Duration::from_secs(60);

/// A model takes its time: others are at work meanwhile. It is over sooner where `is_over` says so.
async fn thinks(time: Duration, is_over: impl Fn() -> bool) {
    let until = Instant::now() + time;
    poll_fn(|cx| {
        if Instant::now() >= until || is_over() {
            return Poll::Ready(());
        }
        std::thread::sleep(Duration::from_millis(1));
        cx.waker().wake_by_ref();
        Poll::Pending
    })
    .await
}

impl Inference for Player {
    fn ask<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        let does = |act: String| format!("think [x]\nact [{act}]");
        let letter = prompt.rsplit("Do this one thing: ").next().unwrap_or_default();
        let what = letter.lines().next().unwrap_or_default();
        let is_trying = prompt.contains("Try this, which another made");
        let answer = if is_trying {
            // (Whoever tries leaves something behind.)
            if prompt.contains("TRIED") { does("reply(right: it ran)".into()) } else { does("terminal.run(echo x > dirt.txt; echo TRI''ED)".into()) }
        } else if !prompt.contains("Do this one thing: ") {
            does("reply(made: all.)".into())
        } else if letter.contains("ok\n[exit 0]") {
            does("reply(made it)".into())
        } else {
            does(format!("terminal.run({}; echo ok)", (self.makes)(what, letter)))
        };
        let ms = if prompt.contains("this one thing: Two, slowly") { 20_000 } else { 40 };
        let two_began = self.two_began.as_ref().filter(|_| !is_trying);
        if let Some(began) = two_began.filter(|_| what == "Two") {
            began.store(true, Relaxed);
        }
        Box::pin(async move {
            thinks(Duration::from_millis(ms), || false).await;
            if let Some(began) = two_began.filter(|_| what == "One") {
                thinks(MOST_WAIT, || began.load(Relaxed)).await;
            }
            Ok(answer)
        })
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

const MAIN: &str = "quests/make-a-counter-make-it";
const FAR: &str = "https://models.example/v1";
const HERE: &str = "http://127.0.0.1:1/v1";

fn item(what: &str, from: usize, needs: &[usize]) -> Item {
    Item::new(what, &[from], "tiny", needs, &format!("{what} is there"))
}

/// Two of which neither needs the other.
fn two() -> Vec<Item> {
    vec![item("One", 1, &[]), item("Two", 2, &[])]
}

fn run(test: &str, items: Vec<Item>, server: &str, makes: Makes) -> Run {
    run_with(test, items, server, Player { makes, two_began: None })
}

fn run_with(test: &str, items: Vec<Item>, server: &str, player: Player) -> Run {
    let mut run = Run::new(test, items, &[("app", &[])]);
    let model: Arc<dyn Inference> = Arc::new(player);
    let hands = run.hands.take().unwrap();
    hands.choices.lock().unwrap().app.base = server.to_string();
    // (Looks again at once, and lets others go on in between.)
    let looks = || {
        let mut is_new = true;
        Box::pin(poll_fn(move |cx| {
            std::thread::sleep(std::time::Duration::from_millis(2));
            cx.waker().wake_by_ref();
            if std::mem::take(&mut is_new) { Poll::Pending } else { Poll::Ready(()) }
        })) as Asked<'static, ()>
    };
    run.hands = Some(Hands { asking: Arc::new(move |_, _| model.clone()), looks: Arc::new(looks), ..hands });
    keys(&run, &[]);
    std::fs::create_dir_all(run.machine.folder(MAIN)).unwrap();
    write(&run, "page.txt", "top\n");
    write(&run, "old.txt", "old\n");
    run
}

/// The shape with these keys of its own, and little room left free: this disk may be nearly full.
fn keys(run: &Run, more: &[(&str, &str)]) {
    let keys: Vec<(&str, &str)> = [("text", "One part."), ("leave-mb", "100")].into_iter().filter(|(key, _)| !more.iter().any(|(other, _)| other == key)).chain(more.iter().copied()).collect();
    run.files.write(shape::KIND, "side-by-side", &crate::values(&keys)).unwrap();
}

fn write(run: &Run, name: &str, text: &str) {
    std::fs::write(run.machine.folder(MAIN).join(name), text).unwrap();
}

fn there(run: &Run, name: &str) -> Option<String> {
    std::fs::read_to_string(run.machine.folder(MAIN).join(name)).ok()
}

fn copies(run: &Run) -> std::path::PathBuf {
    run.machine.folder(&format!("{MAIN}.copies"))
}

/// Goes on, and `looks` at each moment: a rest that it gives ends it there.
fn going(run: &Run, mut looks: impl FnMut() -> bool) -> Option<Rest> {
    let hands = run.hands.as_ref().unwrap();
    let mut going = Box::pin(hands.go(&run.name));
    pollster::block_on(poll_fn(|cx| {
        if let Poll::Ready(rest) = going.as_mut().poll(cx) {
            return Poll::Ready(Some(rest.unwrap()));
        }
        if looks() {
            return Poll::Ready(None);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        cx.waker().wake_by_ref();
        Poll::Pending
    }))
}

/// How many items somebody was at work on at once, at the most, and why one waited.
fn most_at_once(run: &Run) -> (usize, BTreeSet<String>, Option<Rest>) {
    let (mut most, mut why) = (0, BTreeSet::new());
    let moments = run.hands.as_ref().unwrap().moments.clone();
    let rest = going(run, || {
        for quest in moments.all().into_values() {
            most = most.max(quest.at.len());
            why.extend(quest.in_turn.map(|why| format!("{why:?}")));
        }
        false
    });
    (most, why, rest)
}

fn is_copied(run: &Run) -> bool {
    run.machine.asked.lock().unwrap().iter().any(|work| matches!(work, Work::Copy { .. }))
}

fn pages(what: &str, _: &str) -> String {
    match what {
        "One" => "echo one > one.txt; mkdir -p node_modules; echo x > node_modules/x.js; rm old.txt".into(),
        "Two" => "echo two > two.txt".into(),
        _ => "cat one.txt two.txt > both.txt".into(),
    }
}

fn site() -> Vec<Item> {
    [two(), vec![item("Both", 1, &[1, 2])]].concat()
}

fn site_is_there(run: &Run, when: &str) {
    let has = |name: &str| there(run, name);
    assert_eq!((has("one.txt"), has("two.txt"), has("both.txt")), (Some("one\n".into()), Some("two\n".into()), Some("one\ntwo\n".into())), "{when}");
    assert_eq!((has("old.txt"), has("page.txt"), has("node_modules/x.js")), (None, Some("top\n".into()), None), "{when}");
    let job = run.job();
    assert!(job.items.len() == 3 && job.items.iter().all(|item| matches!(item.state, State::Done { .. })), "{when}: {:?}", job.items);
    assert!(run.quest().ended.is_some(), "{when}");
}

#[test]
fn two_are_made_at_once_each_in_its_copy_and_what_needs_both_finds_both() {
    // (Else One may be made before the copy for Two is there, on a busy computer.)
    let run = run_with("side", site(), FAR, Player { makes: pages, two_began: Some(AtomicBool::new(false)) });
    let (most, why, rest) = most_at_once(&run);
    assert_eq!((most, rest), (2, Some(Rest::Ended)), "{why:?} {:?} {:?}", run.job().in_turn, run.machine.asked.lock().unwrap());
    site_is_there(&run, "at once");
    assert!(!copies(&run).exists(), "the copies are gone");
    // (Only the last, which was alone, was tried in the folder itself.)
    assert!(there(&run, "dirt.txt").is_some());
    // (What whoever tried one of the two left behind did not come along with it.)
    let joined: Vec<Vec<String>> = run.job().items.iter().filter_map(|item| Some(item.part.as_ref()?.join.as_ref()?.files.clone())).collect();
    assert_eq!(joined, [vec!["old.txt".to_string(), "one.txt".into()], vec!["two.txt".into()]]);
    let quest = run.quest();
    let letter = run.said(quest.turns.iter().position(|turn| turn.item == 1).unwrap());
    assert!(letter.contains("Others make these beside you, in copies of their own. Leave them out:\n- Two") && letter.contains("One part."), "{letter}");
    assert!(letter.contains("These are made after yours, by others. Leave them out:\n- Both"), "{letter}");
    let last = run.said(quest.turns.iter().position(|turn| turn.item == 3).unwrap());
    assert!(!last.contains("Leave them out"), "all it needs is made: {last}");
    // Whoever made one of the two never wrote in the folder.
    let asked = run.machine.asked.lock().unwrap().clone();
    let of = |file: &str| asked.iter().filter_map(|work| matches!(work, Work::Run { command, .. } if command.contains(file)).then(|| work.folder().to_string())).collect::<Vec<_>>();
    assert_eq!((of("one > one.txt"), of("two > two.txt")), (vec![format!("/home/user/{MAIN}.copies/make-a-counter-make-it-1.1/own")], vec![format!("/home/user/{MAIN}.copies/make-a-counter-make-it-1.2/own")]));
    run.end();
}

fn how_much_is_asked(test: &str) -> usize {
    let whole = run(test, site(), FAR, pages);
    whole.go();
    let asked = whole.machine.asked.lock().unwrap().len();
    whole.end();
    asked
}

fn at_each_moment(last: usize, does: impl Fn(usize) + Sync) {
    let (next, does) = (&std::sync::atomic::AtomicUsize::new(1), &does);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(move || while let Some(after) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).filter(|after| *after <= last) { does(after) });
        }
    });
}

/// Until this many things were asked of the machine. Before an item is found right nothing of it is in the folder.
fn until(run: &Run, after: usize, does: impl Fn() -> bool) -> Option<Rest> {
    going(run, || {
        // (The folder first: an item is found right before it is joined.)
        let has = [there(run, "one.txt").is_some() || there(run, "old.txt").is_none(), there(run, "two.txt").is_some()];
        let job = run.job();
        for (at, has) in has.into_iter().enumerate() {
            assert!(!has || matches!(job.items[at].state, State::Done { .. }), "after {after}: {} is in the folder before it is right", job.items[at].what);
        }
        run.machine.asked.lock().unwrap().len() >= after && does()
    })
}

#[test]
fn the_app_may_be_closed_at_any_moment_of_a_copy_and_a_join_and_all_comes_out_the_same() {
    at_each_moment(how_much_is_asked("parts-closing"), |after| {
        let run = run(&format!("parts-closed-{after}"), site(), FAR, pages);
        until(&run, after, || true);
        asks::nobody_is_left(&run.files).unwrap();
        if run.quest().ended.is_none() {
            assert_eq!(run.go(), Rest::Ended, "closed after {after}");
            assert!(!copies(&run).exists(), "closed after {after}: the copies are gone");
        }
        site_is_there(&run, &format!("closed after {after}"));
        run.end();
    });
}

#[test]
fn the_person_may_stop_all_at_any_moment_and_let_them_go_on() {
    at_each_moment(how_much_is_asked("parts-stopping"), |after| {
        let mut run = run(&format!("parts-stopped-{after}"), site(), FAR, pages);
        let stop = run.hands.as_ref().unwrap().stop.clone();
        let rest = until(&run, after, || {
            stop.now();
            false
        });
        if rest != Some(Rest::Ended) {
            assert!(rest == Some(Rest::Stopped) && run.job().is_stopped, "stopped after {after}: {rest:?}");
            assert!(run.quest().turns.iter().all(|turn| turn.ended.is_some()), "stopped after {after}: somebody works on");
            go_on(&run.files, &run.name).unwrap();
            run.hands.as_mut().unwrap().stop = crate::Stop::default();
            assert_eq!(run.go(), Rest::Ended, "stopped after {after}");
        }
        site_is_there(&run, &format!("stopped after {after}"));
        run.end();
    });
}

#[test]
fn where_two_changed_the_same_file_another_joins_the_two_and_nothing_is_lost() {
    let run = run("parts-same", two(), FAR, |what, letter| match what {
        "One" => "echo one >> page.txt".into(),
        "Two" => "echo two >> page.txt; echo two > two.txt".into(),
        _ => {
            assert!(what == "\"Two\" joined with \"One\"" || what == "\"One\" joined with \"Two\"", "{what}");
            assert!(letter.contains("- page.txt: how others made it is in to-join/page.txt"), "{letter}");
            "tail -n +2 to-join/page.txt >> page.txt".into()
        }
    });
    assert_eq!(run.go(), Rest::Ended);
    let page = there(&run, "page.txt").unwrap();
    assert_eq!(page.lines().collect::<BTreeSet<_>>(), BTreeSet::from(["top", "one", "two"]), "{page}");
    assert_eq!((there(&run, "two.txt").as_deref(), there(&run, "to-join/page.txt")), (Some("two\n"), None));
    let job = run.job();
    assert!(job.items.len() == 3 && matches!(job.items[2].state, State::Done { .. }), "{:?}", job.items);
    assert!(!copies(&run).exists());
    run.end();
}

/// It cannot be joined: nothing of the second is in the folder, and it is told where it is.
#[test]
fn what_nobody_could_join_stays_in_its_copy_and_the_folder_has_the_first_alone() {
    let run = run("parts-not-joined", two(), FAR, |what, _| match what {
        "One" => "echo one >> page.txt".into(),
        "Two" => "echo two >> page.txt; echo two > two.txt".into(),
        _ => "true".into(),
    });
    going(&run, || {
        // (Once its copy is whole and written down: one the app was closed in the middle of is thrown away by nobody.)
        if run.job().items.get(2).is_some_and(|item| item.has_copies) {
            job::change(&run.files, &run.job().name, |job| job.leave(3, "never mind")).unwrap();
            return true;
        }
        false
    });
    asks::nobody_is_left(&run.files).unwrap();
    assert_eq!(run.go(), Rest::Ended);
    let first = there(&run, "page.txt").unwrap();
    assert!(first == "top\none\n" || first == "top\ntwo\n", "{first}");
    // What is nowhere else is kept, and the person is told where.
    let open = run.quest().told.unwrap().open;
    let kept: Vec<String> = copies(&run).read_dir().unwrap().map(|one| one.unwrap().file_name().into_string().unwrap()).collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept.iter().all(|one| open.contains(&format!("it is in {MAIN}.copies/{one}/own"))), "{open}");
    run.end();
}

#[test]
fn a_file_it_is_not_about_goes_back_once_and_then_comes_along() {
    let items = vec![Item { files: vec!["one.txt".into()], ..item("One", 1, &[]) }, item("Two", 2, &[])];
    let run = run("parts-outside", items, FAR, |what, letter| match what {
        "One" if letter.contains("You changed, made or removed what this is not about: old.txt") => "cat to-join/old.txt".into(),
        "One" => "echo one > one.txt; echo new > old.txt".into(),
        _ => "echo two > two.txt".into(),
    });
    assert_eq!(run.go(), Rest::Ended);
    let job = run.job();
    assert_eq!((there(&run, "one.txt").as_deref(), there(&run, "old.txt").as_deref()), (Some("one\n"), Some("new\n")));
    assert_eq!(run.quest().turns.iter().filter(|turn| turn.item == 1 && !turn.is_trying).count(), 2, "it was sent back once");
    assert!(job.items[0].unseen.iter().any(|unseen| unseen.contains("old.txt")), "{:?}", job.items[0].unseen);
    run.end();
}

#[test]
fn parts_that_were_joined_to_what_others_made_are_tried_together() {
    let run = run("parts-together", two(), FAR, pages);
    assert_eq!(run.go(), Rest::Ended);
    let job = run.job();
    let whole = &job.items[2];
    assert_eq!((whole.what.as_str(), &whole.needs[..]), ("All of it together", &[1, 2][..]));
    assert!(matches!(&whole.state, State::Done { by, .. } if by == "tester"));
    run.end();
}

#[test]
fn a_folder_that_is_too_large_or_a_disk_that_is_too_full_is_not_copied_and_all_is_made_in_turn() {
    for (test, key, why) in [("parts-full", ("leave-mb", "1000000"), InTurn::Room), ("parts-large", ("most-mb", "1"), InTurn::Size)] {
        let run = run(test, site(), FAR, pages);
        keys(&run, &[key]);
        write(&run, "large.bin", &"x".repeat(3 << 20));
        let (most, said, rest) = most_at_once(&run);
        assert_eq!((most, rest, run.job().in_turn), (1, Some(Rest::Ended), Some(why)));
        assert!(!is_copied(&run) && said.contains(&format!("{why:?}")), "{said:?}");
        assert_eq!(there(&run, "both.txt").as_deref(), Some("one\ntwo\n"));
        run.end();
    }
}

#[test]
fn at_a_server_that_answers_one_at_a_time_they_go_in_turn_and_it_is_said() {
    let run = run("parts-in-turn", site(), HERE, pages);
    let (most, why, rest) = most_at_once(&run);
    assert_eq!((most, why, rest), (1, BTreeSet::from(["Model".to_string()]), Some(Rest::Ended)));
    site_is_there(&run, "in turn");
    run.end();
}

/// What may begin, without doing it, beside those that go on already.
fn begins(run: &Run, going: Vec<Going<'static>>) -> (Vec<Next>, Option<InTurn>) {
    let hands = run.hands.as_ref().unwrap();
    let (came, mut now) = (Rc::new(RefCell::new(Vec::new())), AtOnce(going));
    let waits = hands.begin_what_can(&run.quest(), &run.job(), &mut now, |next| {
        came.borrow_mut().push(next);
        Box::pin(std::future::pending())
    });
    let came = came.borrow().clone();
    (came, waits.unwrap())
}

#[test]
fn while_one_runs_a_long_command_or_waits_for_a_yes_another_begins() {
    let run = run("parts-long", two(), HERE, pages);
    let name = job::change(&run.files, &run.job().name, |job| {
        job.has_a_copy(1, "sandbox")?;
        job.copy_is_there(1)?;
        job.begin(1)
    })
    .unwrap()
    .name;
    let one = || vec![Going { next: Next::Do(1), place: Place::Own, server: Some(HERE.into()), work: Box::pin(std::future::pending()) }];
    let moments = run.hands.as_ref().unwrap().moments.clone();
    let works = moments.of(&run.name, &key(&name, 1), "x");
    assert_eq!(begins(&run, one()), (vec![], Some(InTurn::Model)), "its model answers it");
    works.does(Doing::Runs("terminal.run(npm test)".into()));
    assert_eq!(begins(&run, one()), (vec![], Some(InTurn::Model)), "it has only just begun to");
    keys(&run, &[("long-command", "1")]);
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert_eq!(begins(&run, one()), (vec![Next::Copy(2)], None));
    keys(&run, &[]);
    let thing = Thing { shown: "run: x".into(), kind: None };
    let n = asks::put(&run.files, &run.name, Question::may(Some((name, 1)), thing, "it needs it", true)).unwrap();
    assert_eq!(begins(&run, one()), (vec![Next::Copy(2)], None));
    change(&run.files, &run.name, |quest| {
        quest.questions[n].answered = Some(asks::Answered { with: None, at: now() });
        Ok(())
    })
    .unwrap();
    assert_eq!(begins(&run, one()).0, []);
    drop(works);
    run.end();
}

#[test]
fn where_each_command_asks_no_copies_are_made_so_nobody_is_asked_more() {
    let run = run("parts-asks", two(), FAR, pages);
    assert_eq!(begins(&run, Vec::new()).0, [Next::Copy(1)]);
    let computer = || Known { home: "/Users/pat/dry".into(), tilde: "/Users/pat".into(), has: "on the person's own computer.".into() };
    for (asks, first) in [(false, Next::Copy(1)), (true, Next::Do(1))] {
        run.machine.desk.works_in(Machines { chosen: Machine::Computer, computer: Ok(computer()), asks, ..Machines::default() });
        let (came, waits) = begins(&run, Vec::new());
        assert_eq!((came, asks.then_some(InTurn::Asks)), (vec![first], waits.filter(|_| asks)));
    }
    run.end();
}

#[test]
fn a_question_holds_its_own_item_and_the_others_go_on() {
    let run = run("parts-question", two(), FAR, pages);
    let job = run.job().name;
    job::change(&run.files, &job, |job| {
        job.items[0].state = State::ToBeTried { did: "made".into() };
        Ok(())
    })
    .unwrap();
    asks::put(&run.files, &run.name, Question::untried(&job, 1, "One", "nobody could")).unwrap();
    assert_eq!(begins(&run, Vec::new()).0.into_iter().map(Next::item).collect::<Vec<_>>(), [2]);
    assert_eq!(run.go(), Rest::NeedsYou);
    assert!(matches!(run.job().items[1].state, State::Done { .. }));
    run.end();
}

/// Nothing made in the sandbox comes onto the computer because another place was picked meanwhile.
#[test]
fn what_was_made_on_another_machine_is_not_joined() {
    let run = run("parts-machine", two(), FAR, pages);
    let job = job::change(&run.files, &run.job().name, |job| {
        job.has_a_copy(1, "computer")?;
        job.copy_is_there(1)?;
        job.items[0].state = State::Done { by: "tester".into(), saw: "ok".into(), showed: Vec::new(), did: "made".into() };
        Ok(())
    })
    .unwrap();
    let why = pollster::block_on(run.hands.as_ref().unwrap().join(&job, 1)).unwrap_err().to_string();
    assert!(why.contains("nothing of it comes into the folder") && run.machine.asked.lock().unwrap().is_empty(), "{why}");
    run.end();
}

/// What is made where others make their own anew is told, and nobody misses it unawares; what an item is about comes along.
#[test]
fn what_is_left_out_is_told_and_what_an_item_is_about_comes_along_whatever_its_name() {
    let items = vec![item("One", 1, &[]), Item { files: vec!["target/two.txt".into()], ..item("Two", 2, &[]) }];
    let run = run("parts-left", items, FAR, |what, _| match what {
        "One" => "mkdir -p target __pycache__; echo one > target/report.txt; echo x > __pycache__/x; echo one > one.txt".into(),
        _ => "mkdir -p target; echo two > target/two.txt".into(),
    });
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!((there(&run, "target/report.txt"), there(&run, "target/two.txt").as_deref()), (None, Some("two\n")));
    let unseen = &run.job().items[0].unseen;
    assert!(unseen.len() == 1 && unseen[0].contains("target from its copy: it is not in the folder"), "{unseen:?}");
    let quest = run.quest();
    let tried = run.said(quest.turns.iter().position(|turn| turn.item == 1 && turn.is_trying).unwrap());
    assert!(tried.contains("do not come into the folder, for they are made anew where they are needed: target."), "{tried}");
    assert!(quest.told.unwrap().open.contains("target from its copy"));
    run.end();
}

/// Two parts may use git at once: what it keeps is no file that a model could join.
#[test]
fn what_git_keeps_is_not_joined_and_a_commit_in_a_copy_is_told() {
    let run = run("parts-git", two(), FAR, |what, _| match what {
        "One" => "echo one > one.txt; echo 2 > .git/index; echo 2 > .git/refs/heads/main".into(),
        _ => "echo two > two.txt; echo 3 > .git/index".into(),
    });
    std::fs::create_dir_all(run.machine.folder(MAIN).join(".git/refs/heads")).unwrap();
    ["index", "HEAD", "refs/heads/main"].iter().for_each(|file| write(&run, &format!(".git/{file}"), "1\n"));
    assert_eq!(run.go(), Rest::Ended);
    let job = run.job();
    assert!(job.items.iter().all(|item| !item.what.contains("joined with")), "{:?}", job.items);
    assert_eq!((there(&run, ".git/index").as_deref(), there(&run, ".git/refs/heads/main").as_deref()), (Some("1\n"), Some("1\n")));
    assert_eq!((there(&run, "one.txt").is_some(), there(&run, "two.txt").is_some()), (true, true));
    assert!(job.items[0].unseen.iter().any(|one| one.contains("committed")) && job.items[1].unseen.is_empty(), "{:?}", job.items);
    run.end();
}

const MANY: usize = 500;

fn many(what: &str, _: &str) -> String {
    match what {
        "One" => format!("for n in $(seq 1 {MANY}); do echo x > a-file-with-a-long-name-of-its-own-$n.txt; done"),
        _ => "echo two > two.txt".into(),
    }
}

fn how_many(run: &Run) -> usize {
    std::fs::read_dir(run.machine.folder(MAIN)).unwrap().filter(|one| one.as_ref().unwrap().file_name().to_str().unwrap().starts_with("a-file") && !one.as_ref().unwrap().file_name().to_str().unwrap().ends_with("taken-in")).count()
}

#[test]
fn all_that_was_changed_is_known_however_much_it_is() {
    let run = run("parts-many", two(), FAR, many);
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!((how_many(&run), run.job().items[0].part.as_ref().unwrap().changed.as_ref().unwrap().len()), (MANY, MANY));
    run.end();
}

#[test]
fn a_stop_in_the_middle_of_a_join_leaves_all_of_it_in_the_folder() {
    let run = run("parts-stop-join", two(), FAR, many);
    let stop = run.hands.as_ref().unwrap().stop.clone();
    let rest = going(&run, || {
        if how_many(&run) > 0 {
            stop.now();
        }
        false
    });
    assert_eq!((rest, how_many(&run)), (Some(Rest::Stopped), MANY));
    run.end();
}

#[test]
fn the_copies_of_one_that_was_joined_and_sent_back_are_thrown_away_too() {
    let run = run("parts-back", site(), FAR, pages);
    let is_sent = std::cell::Cell::new(false);
    let rest = going(&run, || {
        let is_in = |item: &Item| item.part.as_ref().is_some_and(|part| part.is_joined);
        if !is_sent.get() && run.job().items[..2].iter().all(is_in) {
            job::change(&run.files, &run.job().name, |job| job.send_back(1, "Not so.", "now")).unwrap();
            is_sent.set(true);
        }
        false
    });
    assert_eq!((rest, is_sent.get(), run.job().items[0].part.is_some()), (Some(Rest::Ended), true, false));
    assert!(!copies(&run).exists());
    run.end();
}

/// What the machine was asked last.
fn last_asked(run: &Run) -> Option<Work> {
    run.machine.asked.lock().unwrap().last().cloned()
}

/// Goes on to the end, and once, in the moment the code looks at what this item, found right, is to be joined with, the person
/// sends it back. `is_so`: whether it is that moment for them.
fn sent_back_as_it_is_compared(run: &Run, is_so: impl Fn(&Job, usize) -> bool) -> (Option<Rest>, usize) {
    let mut sent = 0;
    let rest = going(run, || {
        let job = run.job();
        for (n, item) in job.numbered().take(if sent == 0 { 2 } else { 0 }) {
            let own = format!("{}.{n}/{OWN}", job.name);
            let is_compared = matches!(item.state, State::Done { .. }) && matches!(last_asked(run), Some(Work::Compare { to, .. }) if to == own);
            if is_compared && is_so(&job, n) && item.part.as_ref().is_some_and(|part| part.join.is_none()) {
                job::change(&run.files, &job.name, |job| job.send_back(n, "Make it better.", "now")).unwrap();
                sent = n;
            }
        }
        let job = run.job();
        let is_at_work = |n: usize| job.items.get(n - 1).is_some_and(|item| item.state == State::AtWork);
        assert!(!(sent > 0 && is_at_work(sent) && is_at_work(3)), "it is made again, and what was sent back is joined");
        let has = |file: &str| there(run, file).is_some();
        assert!(sent == 0 || matches!(job.items[sent - 1].state, State::Done { .. }) || !has(["one.txt", "two.txt"][sent - 1]), "what was sent back is in the folder");
        false
    });
    (rest, sent)
}

#[test]
fn one_sent_back_while_the_join_compares_is_not_joined_as_it_was() {
    let run = run("parts-back-compared", two(), FAR, |what, letter| match what {
        _ if what.contains("joined with") => "tail -n +2 to-join/page.txt >> page.txt".into(),
        "One" | "Two" if letter.contains("Make it better.") => "echo better >> page.txt; echo x > better.txt".into(),
        "One" => "echo one >> page.txt; echo 1 > one.txt".into(),
        _ => "echo two >> page.txt; echo 2 > two.txt".into(),
    });
    let is_second = |job: &Job, n: usize| job.is_in_the_folder(3 - n);
    let (rest, sent) = sent_back_as_it_is_compared(&run, is_second);
    assert_eq!((rest, sent > 0), (Some(Rest::Ended), true));
    let page = there(&run, "page.txt").unwrap();
    assert_eq!((page.lines().collect::<BTreeSet<_>>(), there(&run, "better.txt").is_some()), (BTreeSet::from(["top", "one", "two", "better"]), true), "{page}");
    assert!(run.job().items.iter().all(|item| matches!(item.state, State::Done { .. })), "{:?}", run.job().items);
    run.end();
}

/// The same where nothing is in its way.
#[test]
fn one_sent_back_before_its_join_was_begun_comes_into_the_folder_only_once_it_is_right_again() {
    let run = run("parts-back-first", two(), FAR, |what, letter| match what {
        _ if letter.contains("Make it better.") => "echo x > better.txt".into(),
        _ => pages(what, letter),
    });
    let (rest, sent) = sent_back_as_it_is_compared(&run, |_, _| true);
    assert_eq!((rest, sent > 0, there(&run, "better.txt").is_some()), (Some(Rest::Ended), true, true));
    run.end();
}

/// Another is at work, and lets go before the join is over. The person changes the folder after the stop: nothing is joined
/// over that again.
#[test]
fn a_join_that_a_stop_let_end_is_written_down_and_not_done_again() {
    let mut run = run("parts-stop-written", vec![item("One", 1, &[]), item("Two, slowly", 2, &[])], FAR, many);
    let stop = run.hands.as_ref().unwrap().stop.clone();
    let rest = going(&run, || {
        if how_many(&run) > 0 {
            stop.now();
        }
        false
    });
    let is_in = |run: &Run| run.job().items[0].part.as_ref().unwrap().is_joined;
    assert_eq!((rest, how_many(&run), run.job().is_stopped, is_in(&run)), (Some(Rest::Stopped), MANY, true, true));
    write(&run, "a-file-with-a-long-name-of-its-own-5.txt", "mine\n");
    go_on(&run.files, &run.name).unwrap();
    run.hands.as_mut().unwrap().stop = crate::Stop::default();
    job::change(&run.files, &run.job().name, |job| job.leave(2, "not now")).unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(there(&run, "a-file-with-a-long-name-of-its-own-5.txt").as_deref(), Some("mine\n"));
    run.end();
}
