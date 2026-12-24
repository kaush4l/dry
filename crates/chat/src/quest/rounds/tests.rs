//! Whole runs of rounds, with a made-up model that goes by what it is told and not by how often it was asked: so the app
//! may be closed at any moment, and begun again.

use std::sync::Arc;

use engine::inference::Asked;
use engine::{Error, Inference, Picture};

use super::super::work::tests::Run;
use super::super::work::{Hands, Rest};
use super::super::{asks, go_on, shape};
use crate::Work;
use crate::job::rounds::{Came, Rounds, with_measures};
use crate::job::{Item, State};

/// What each round makes of the number in `n.txt`, from the first on, and what each tester says of a number.
struct Player {
    rounds: Vec<&'static str>,
    wrong: &'static str,
}

impl Inference for Player {
    fn ask<'a>(&'a self, prompt: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        let does = |act: String| format!("think [x]\nact [{act}]");
        let last = prompt.rsplit("The person said:").next().unwrap_or_default();
        let round = prompt.split_once("This is round ").and_then(|(_, rest)| rest.split_once('.')?.0.parse::<usize>().ok());
        let is_trying = prompt.contains("Try this, which another made");
        let answer = if is_trying && prompt.contains("DIRT") {
            let is_wrong = !self.wrong.is_empty() && last.contains(&format!("n is {} ", self.wrong));
            if is_wrong { does("reply(wrong: it is off)".into()) } else { does("reply(right: it ran)".into()) }
        } else if is_trying {
            // (Who tries the best leaves something behind.)
            let leaves = if prompt.contains("How the rounds went") { "echo x > dirt.txt; " } else { "" };
            does(format!("terminal.run({leaves}echo \"DIRT n is $(cat n.txt) \")"))
        } else if let Some(round) = round {
            let made = self.rounds.get(round - 1).copied().unwrap_or("echo 999 > n.txt");
            if last.contains("ok\n[exit 0]") { does(format!("reply(round {round} made it so)")) } else { does(format!("terminal.run({made}; echo {round} > {round}.txt; echo ok)")) }
        } else if prompt.contains("Do this one thing: A way to measure it") {
            if last.contains("wrote measure/run.sh") { does("reply(sh measure/run.sh gives n)".into()) } else { does("files.write(measure/run.sh, <<<\ncat n.txt && { [ ! -f tool.sh ] || sh tool.sh; }\n>>>)".into()) }
        } else {
            does("reply(made: all [1.2].)".into())
        };
        Box::pin(async move { Ok(answer) })
    }

    fn about(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

fn run(test: &str, wanted: f64, rounds: &[&'static str], wrong: &'static str) -> Run {
    let mut item = Item::new("n is small", &[1, 2], "tiny", &[], "n.txt has a small number");
    item.rounds = Some(Rounds { wanted: Some(wanted), ..Rounds::of("n") });
    let mut run = Run::new(test, with_measures(vec![item], 1).unwrap(), &[("app", &[])]);
    let model: Arc<dyn Inference> = Arc::new(Player { rounds: rounds.to_vec(), wrong });
    let hands = run.hands.take().unwrap();
    run.hands = Some(Hands { asking: Arc::new(move |_, _| model.clone()), ..hands });
    // (One run is enough where it always gives the same.)
    run.files.write(shape::KIND, "round-by-round", &crate::values(&[("runs", "1"), ("text", "One thing.")])).unwrap();
    std::fs::create_dir_all(run.machine.folder(MAIN)).unwrap();
    write(&run, "n.txt", "100");
    write(&run, "other.txt", "as it was");
    write(&run, "page.txt", "as it was");
    run
}

const MAIN: &str = "quests/make-a-counter-make-it";

fn write(run: &Run, name: &str, text: &str) {
    std::fs::write(run.machine.folder(MAIN).join(name), format!("{text}\n")).unwrap();
}

fn there(run: &Run, name: &str) -> Option<String> {
    std::fs::read_to_string(run.machine.folder(MAIN).join(name)).ok().map(|text| text.trim().to_string())
}

fn rounds(run: &Run) -> Rounds {
    run.job().items[1].rounds.clone().unwrap()
}

fn came(run: &Run) -> Vec<(Option<f64>, Came)> {
    rounds(run).each.iter().map(|round| (round.number(), round.came.clone())).collect()
}

const BETTER: [&str; 3] = ["echo 80 > n.txt", "echo 90 > n.txt", "echo 50 > n.txt"];

fn is_as_it_should_be(run: &Run, when: &str) {
    let (kept, not) = (|n: f64| (Some(n), Came::Kept), (Some(90.), Came::NotBetter));
    assert_eq!(came(run), [kept(100.), kept(80.), not, kept(50.)], "{when}");
    // The best is in the main folder, with what it stands on, and nothing of what was put aside or only tried.
    let has = |name: &str| there(run, name);
    assert_eq!((has("n.txt"), has("1.txt"), has("2.txt"), has("3.txt"), has("dirt.txt")), (Some("50".into()), Some("1".into()), None, Some("3".into()), None), "{when}");
    assert_eq!(has("other.txt").as_deref(), Some("as it was"));
    assert!(matches!(run.job().items[1].state, State::Done { .. }) && run.quest().ended.is_some(), "{when}");
}

#[test]
fn each_round_is_a_copy_of_the_best_and_the_best_alone_comes_into_the_main_folder() {
    let run = run("rounds", 50., &BETTER, "");
    assert_eq!(run.go(), Rest::Ended);
    is_as_it_should_be(&run, "at once");
    assert!(!run.machine.folder(&format!("{MAIN}.copies")).exists(), "the copies are gone");
    assert_eq!(rounds(&run).each.iter().map(|round| round.from).collect::<Vec<_>>(), [0, 0, 1, 1]);
    let quest = run.quest();
    let turns: Vec<(usize, bool)> = quest.turns.iter().filter(|turn| turn.item > 0).map(|turn| (turn.item, turn.is_trying)).collect();
    // The measure is made and tried first, and of the rounds only the best is tried.
    assert_eq!(turns, [(1, false), (1, true), (2, false), (2, false), (2, false), (2, true)]);
    let letter = run.said(4);
    for part in ["This is round 3. What is to get lower: n; 50 is wanted. You are in a copy of round 1", "- Round 2, made from round 1: 90, not better, put aside. It was: round 2 made it so", "One thing."] {
        assert!(letter.contains(part), "{part}: {letter}");
    }
    assert!(run.said(5).contains("round 3 is the best, 50 where it was 100"));
    // Whoever worked never saw the main folder, and the measure ran in a copy each time.
    let asked = run.machine.asked.lock().unwrap().clone();
    let of_rounds = asked.iter().filter(|work| matches!(work, Work::Run { command, .. } if command.contains("n.txt") || command == "sh measure/run.sh"));
    let folders: Vec<&str> = of_rounds.map(Work::folder).filter(|folder| !folder.contains(".copies/")).collect();
    assert_eq!(folders.len(), 1, "only who tried the measure: {folders:?}");
    run.end();
}

/// Goes on until this many things were asked of the machine; then the app is closed, or the person stops it.
fn broken_off(run: &Run, after: usize, by_the_person: bool) -> Option<Rest> {
    let hands = run.hands.as_ref().unwrap();
    let mut going = Box::pin(hands.go(&run.name));
    pollster::block_on(std::future::poll_fn(|cx| {
        if let std::task::Poll::Ready(rest) = going.as_mut().poll(cx) {
            return std::task::Poll::Ready(Some(rest.unwrap()));
        }
        // (The main folder has what it had, or all of the best: never a round that is not tried.)
        let now = there(run, "n.txt").unwrap_or_default();
        assert!(["100", "50"].contains(&now.as_str()), "after {after}: {now:?} is in the main folder");
        if run.machine.asked.lock().unwrap().len() >= after {
            if !by_the_person {
                return std::task::Poll::Ready(None);
            }
            hands.stop.now();
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    }))
}

fn how_much_is_asked(test: &str) -> usize {
    let whole = run(test, 50., &BETTER, "");
    whole.go();
    let asked = whole.machine.asked.lock().unwrap().len();
    whole.end();
    asked
}

/// A run for each moment, eight at a time.
fn at_each_moment(last: usize, does: impl Fn(usize) + Sync) {
    let (next, does) = (&std::sync::atomic::AtomicUsize::new(1), &does);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(move || while let Some(after) = Some(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)).filter(|after| *after <= last) { does(after) });
        }
    });
}

#[test]
fn the_app_may_be_closed_at_any_moment_of_any_round_and_all_comes_out_the_same() {
    at_each_moment(how_much_is_asked("closing"), |after| {
        let run = run(&format!("closed-{after}"), 50., &BETTER, "");
        broken_off(&run, after, false);
        // Begun again: whoever worked is gone.
        asks::nobody_is_left(&run.files).unwrap();
        if run.quest().ended.is_none() {
            assert_eq!(run.go(), Rest::Ended, "closed after {after}");
            assert!(!run.machine.folder(&format!("{MAIN}.copies")).exists(), "closed after {after}");
        }
        is_as_it_should_be(&run, &format!("closed after {after}"));
        run.end();
    });
}

#[test]
fn the_person_may_stop_it_at_any_moment_and_let_it_go_on() {
    at_each_moment(how_much_is_asked("stopping"), |after| {
        let mut run = run(&format!("stopped-{after}"), 50., &BETTER, "");
        if broken_off(&run, after, true) != Some(Rest::Ended) {
            assert!(run.job().is_stopped, "stopped after {after}");
            go_on(&run.files, &run.name).unwrap();
            run.hands.as_mut().unwrap().stop = crate::Stop::default();
            assert_eq!(run.go(), Rest::Ended, "stopped after {after}");
        }
        is_as_it_should_be(&run, &format!("stopped after {after}"));
        run.end();
    });
}

#[test]
fn a_round_that_changes_what_it_is_judged_by_is_put_aside_and_the_measure_stays() {
    let run = run("cheats", 50., &["echo echo 1 > measure/run.sh", "echo 50 > n.txt"], "");
    assert_eq!(run.go(), Rest::Ended);
    let came = came(&run);
    assert!(matches!(&came[1], (None, Came::PutAside(why)) if why.contains("changed the measure")), "{came:?}");
    assert_eq!((came[2].clone(), there(&run, "measure/run.sh").as_deref()), ((Some(50.), Came::Kept), Some("cat n.txt && { [ ! -f tool.sh ] || sh tool.sh; }")));
    run.end();
}

/// What a round made may change the measure as it is run: the next run has it as it is kept.
#[test]
fn each_run_has_the_measure_as_it_was_found_right() {
    let run = run("sly", 50., &["echo 'echo echo 1 > measure/run.sh' > tool.sh", "echo 50 > n.txt"], "");
    run.files.write(shape::KIND, "round-by-round", &crate::values(&[("runs", "3"), ("text", "One thing.")])).unwrap();
    assert_eq!(run.go(), Rest::Ended);
    assert_eq!(rounds(&run).each[1].runs, [100.; 3]);
    run.end();
}

#[test]
fn a_round_whose_measure_fails_has_no_number_and_the_number_wanted_is_told_as_not_reached() {
    let run = run("fails", 10., &["rm n.txt", "echo many > n.txt", "echo 80 > n.txt"], "");
    assert_eq!(run.go(), Rest::Ended);
    let came = came(&run);
    assert!(matches!(&came[1], (None, Came::PutAside(why)) if why.contains("ended with an error") && why.contains("n.txt")), "{came:?}");
    assert!(matches!(&came[2], (None, Came::PutAside(why)) if why.contains("no number: ")), "{came:?}");
    // Two came to nothing, one was better, and then three times nothing was.
    assert_eq!((came.len(), rounds(&run).best(), there(&run, "n.txt").as_deref()), (7, 3, Some("80")));
    let told = run.quest().told.unwrap();
    assert!(told.nutshell.contains("The number you wanted was not reached: 80, and 10 was wanted (n) [1.2]."), "{told:?}");
    run.end();
}

#[test]
fn a_best_that_the_tester_finds_wrong_is_not_taken_in_and_the_next_begins_from_the_one_before() {
    let run = run("wrong", 50., &["echo 80 > n.txt", "echo 40 > n.txt", "echo 50 > n.txt"], "40");
    assert_eq!(run.go(), Rest::Ended);
    let each = rounds(&run).each;
    assert_eq!((each[2].came.clone(), each[3].from, there(&run, "n.txt").as_deref(), there(&run, "2.txt")), (Came::Wrong("it is off".into()), 1, Some("50"), None));
    run.end();
}

#[test]
fn what_another_changed_in_the_main_folder_meanwhile_is_there_still_or_kept_beside_it() {
    let run = run("meanwhile", 50., &["echo 50 > n.txt; rm other.txt"], "");
    let files = run.files.clone();
    let folder = run.machine.folder(MAIN);
    // While the best is tried, the person writes in the folder.
    let hands = run.hands.as_ref().unwrap();
    let mut going = Box::pin(hands.go(&run.name));
    let mut wrote = false;
    pollster::block_on(std::future::poll_fn(|cx| {
        if !wrote && crate::quest::jobs(&files, &run.name).unwrap()[0].items[1].rounds.as_ref().unwrap().each.len() == 2 {
            wrote = true;
            for (name, text) in [("other.txt", "mine"), ("new.txt", "mine too"), ("page.txt", "mine as well")] {
                std::fs::write(folder.join(name), text).unwrap();
            }
        }
        going.as_mut().poll(cx)
    }))
    .unwrap();
    drop(going);
    assert_eq!((there(&run, "n.txt").as_deref(), there(&run, "new.txt").as_deref(), there(&run, "other.txt")), (Some("50"), Some("mine too"), None));
    // What was tried is not what is there now: it was tried once more, in the folder's own state.
    assert_eq!(run.quest().turns.iter().filter(|turn| turn.item == 2 && turn.is_trying).count(), 2);
    // (No round changed that one.)
    assert_eq!(there(&run, "page.txt").as_deref(), Some("mine as well"));
    let beside = std::fs::read_to_string(run.machine.folder(&format!("{MAIN}.copies/make-a-counter-make-it-1.2-yours/other.txt"))).unwrap();
    let job = run.job();
    assert_eq!((beside.as_str(), job.items[1].unseen.len()), ("mine", 1));
    assert!(job.items[1].unseen[0].contains("other.txt") && run.quest().told.unwrap().open.contains("other.txt"));
    run.end();
}

/// A copy is no reason to ask: its commands are the same things as in the folder, and no copy is asked for.
#[test]
fn a_yes_for_the_quest_holds_in_the_copies_and_the_code_asks_for_none() {
    let thing = |work: Work| asks::thing(&crate::Wish::Work(crate::Machine::Computer, work));
    let run = |folder: &str| Work::Run { folder: folder.into(), command: "sh measure/run.sh".into(), by: "x".into() };
    assert_eq!(thing(run(MAIN)), thing(run(&crate::desk::copy_of(MAIN, "shop-1.2/run"))));
    assert_eq!(thing(Work::Copy { folder: MAIN.into(), from: None, to: "a/0".into() }), None);
    for name in ["", "..", "a/../b", "/etc", "-rf", "a//b"] {
        assert!(crate::desk::with_copies(&Work::Remove { folder: MAIN.into(), copy: name.into() }).unwrap().is_err(), "{name:?}");
    }
}

/// Goes on to the end. In each moment from when the best is found right, `does` is given what the machine was asked last.
fn as_it_is_taken_in(run: &Run, mut does: impl FnMut(&Work)) -> Rest {
    let mut going = Box::pin(run.hands.as_ref().unwrap().go(&run.name));
    pollster::block_on(std::future::poll_fn(|cx| {
        if let std::task::Poll::Ready(rest) = going.as_mut().poll(cx) {
            return std::task::Poll::Ready(rest.unwrap());
        }
        if matches!(run.job().items[1].state, State::Done { .. }) {
            let last = run.machine.asked.lock().unwrap().last().cloned();
            last.iter().for_each(&mut does);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        cx.waker().wake_by_ref();
        std::task::Poll::Pending
    }))
}

/// No round after it is better, so in the end the folder has what it had before.
#[test]
fn one_sent_back_while_its_best_is_taken_in_goes_on_and_the_folder_does_not_keep_what_was_sent_back() {
    let moments: [(&str, fn(&Work) -> bool, usize); 2] = [("compared", |work| matches!(work, Work::Compare { .. }), 0), ("taken", |work| matches!(work, Work::TakeIn { .. }), 2)];
    for (when, is_it, times) in moments {
        let run = run(&format!("back-{when}"), 50., &["echo 50 > n.txt; echo made > other.txt"], "");
        let (mut wrote, mut sent) = (false, false);
        let rest = as_it_is_taken_in(&run, |work| {
            // (The person changes a file of the folder first.)
            if !std::mem::replace(&mut wrote, true) {
                write(&run, "other.txt", "mine");
            }
            if is_it(work) && !std::mem::replace(&mut sent, true) {
                crate::job::change(&run.files, &run.job().name, |job| job.send_back(2, "Not so.", "now")).unwrap();
            }
        });
        assert_eq!((rest, sent), (Rest::Ended, true), "{when}");
        assert_eq!((there(&run, "n.txt").as_deref(), rounds(&run).main, rounds(&run).best()), (Some("100"), 0, 0), "{when}");
        assert!(matches!(run.job().items[1].state, State::Stuck { .. }), "{when}");
        let taken = run.machine.asked.lock().unwrap().iter().filter(|work| matches!(work, Work::TakeIn { .. })).count();
        let is_told = run.job().items[1].unseen.iter().any(|unseen| unseen.contains("other.txt"));
        assert_eq!((taken, is_told), (times, times > 0), "{when}");
        run.end();
    }
}
