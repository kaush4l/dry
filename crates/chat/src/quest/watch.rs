//! watch.rs: the observer. Plain code that looks at what is kept of one who works, after each step, for a
//! sign that something is off. It asks no model, and says a fact, never what it feels like.
//!
//! ```text
//!   the chat of who works ─► see ─► nothing ─► the work goes on, and no model was asked
//!                                 └► a sign, with its fact ─► the super agent, or `first`: what is done about it
//! ```
//!
//! The numbers, and what a nudge says after the fact, are in `cycles/quest.md` (`cycle.rs`); here as shipped:
//!
//! | sign | seen here when |
//! |---|---|
//! | `SameResult` | one call gave one result three times, and nothing new was changed in between |
//! | `SameError` | an error came again after two different changes |
//! | `MoreThanOne` | who makes a round changed one file three times, with nothing to mend in between |
//! | `NothingMoves` | 40 calls, and the item was not handed in, nor a phase of its plan ended |
//! | `Outside` | a file was changed that the item is not about |
//! | `OnlySaid` | it was handed in, or called right, and no tool showed it (`work.rs` asks `showed`) |
//! | `Full` | what was said was summed up twice, since it no longer fitted |
//! | `NoAnswer` | the model gave no answer, or none that can be read (`work.rs` sees how it ended) |
//!
//! There is no limit on steps here: a sign only says that somebody should look. What came of a sign
//! before counts no more, so each is seen again only when it happens again. Waiting for something that goes
//! on by itself is no circle, a change that is put back is none outside, and a command that fails without a
//! word has its error in common only with itself.

use std::collections::{BTreeMap, BTreeSet};

use engine::format::block;
use engine::react::TOLD_SAME;
use engine::tool::means;
use engine::{Called, Message, Role};
use serde::{Deserialize, Serialize};

use super::cycle::Watching;
use crate::job::{Item, is_in, plain, shows};

/// Calls that change something.
const CHANGE: [&str; 14] = [
    "files.write", "files.edit", "app.create", "app.update", "app.set", "app.delete", "app.call", "theme.apply", "theme.apply_specific", "terminal.run", "terminal.start",
    "terminal.suspend", "terminal.resume", "terminal.stop",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    SameResult,
    SameError,
    MoreThanOne,
    NothingMoves,
    Outside,
    OnlySaid,
    Full,
    NoAnswer,
}

/// A sign, and the fact it was seen by.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub sign: Sign,
    pub fact: String,
    /// What of it is no sentence: the call, the error, the file, or how many.
    pub what: String,
}

/// What is done about a sign without asking anyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum First<'a> {
    /// These words in the chat of who works, which goes on.
    Nudge(&'a str),
    /// Someone new goes on, told only what there is so far.
    NewMember,
    /// The same is asked again, a little later.
    Again,
    AnotherModel,
    /// The item is stuck, with the fact as the reason.
    GiveUp,
    /// Nothing helps but the person.
    Person,
}

/// What is done about this sign, seen for the `times`-th time on this item (0: the first). Each but
/// `NothingMoves` ends in something that is not tried again, so that no circle goes on for ever.
pub fn first(by: &Watching, sign: Sign, times: usize) -> First<'_> {
    use First::*;
    let ways: &[First] = match sign {
        Sign::SameResult => &[Nudge(&by.nudge_same_result), AnotherModel, GiveUp],
        Sign::SameError => &[Nudge(&by.nudge_same_error), AnotherModel, GiveUp],
        // Nobody can take an item apart without understanding it: who works on it is asked for less. That is
        // said again after as many calls more, and never ends the item: a long one is no fault.
        Sign::NothingMoves => &[Nudge(&by.nudge_nothing_moves)],
        // The same: a round is only longer by it.
        Sign::MoreThanOne => &[Nudge(&by.nudge_more_than_one)],
        Sign::Outside => &[Nudge(&by.nudge_outside), NewMember, GiveUp],
        Sign::OnlySaid => &[Nudge(&by.nudge_only_said), AnotherModel, GiveUp],
        Sign::Full => &[NewMember, NewMember, GiveUp],
        Sign::NoAnswer => &[Again, AnotherModel, Person],
    };
    ways[times.min(ways.len() - 1)]
}

/// Whether any of these calls showed something of the work.
pub fn showed(calls: &[Called]) -> bool {
    calls.iter().any(shows)
}

/// The calls among these messages, oldest first, without what the engine told the model about them.
pub fn calls(messages: &[Message]) -> Vec<Called> {
    let read = |message: &Message| (message.role == Role::Tool).then(|| Called::read(&message.words)).flatten();
    messages.iter().filter_map(read).map(|called| Called { result: called.result.split(TOLD_SAME).next().unwrap_or_default().to_string(), ..called }).collect()
}

/// What is off in the work on this item, if anything. `since`: how many messages there were when each
/// sign was last answered. `by`: the numbers it is judged by.
pub fn see(messages: &[Message], item: &Item, since: &BTreeMap<Sign, usize>, by: &Watching) -> Option<Seen> {
    // Each has the messages before its last answer, and those since.
    let looks: [(Sign, fn(&[Message], &[Message], &Item, &Watching) -> Option<(String, String)>); 6] = [
        (Sign::SameError, |_, since, _, by| same_error(&calls(since), by)),
        (Sign::SameResult, |_, since, _, by| same_result(&calls(since), by)),
        (Sign::Outside, |before, since, item, _| outside(&calls(before), &calls(since), &item.files)),
        (Sign::MoreThanOne, |_, since, item, by| item.rounds.as_ref().and_then(|_| more_than_one(&calls(since), by.changes))),
        (Sign::Full, |_, since, _, by| full(since, by.summed)),
        (Sign::NothingMoves, |_, since, _, by| nothing_moves(&calls(since), by.many)),
    ];
    looks.into_iter().find_map(|(sign, look)| {
        let (before, since) = messages.split_at(since.get(&sign).copied().unwrap_or(0).min(messages.len()));
        look(before, since, item, by).map(|(fact, what)| Seen { sign, fact, what })
    })
}

fn is_change(called: &Called) -> bool {
    !called.has_failed() && CHANGE.iter().any(|name| means(name, &called.name))
}

/// One call that gave one result again and again, with nothing new changed since. (The same file written
/// again as it was is nothing new. A look that shows another thing than before is: something moved, by
/// itself or by a command.)
fn same_result(calls: &[Called], by: &Watching) -> Option<(String, String)> {
    let (mut times, mut changed, mut shown) = (BTreeMap::<String, usize>::new(), BTreeSet::new(), BTreeMap::new());
    for called in calls {
        let shows = called.result.lines().map(without_places).collect::<Vec<_>>();
        if shown.insert((&called.name, &called.input), shows.clone()).is_some_and(|before| before != shows) {
            times.clear();
        }
        if only_waits(called) {
            continue;
        }
        let written = called.write();
        if is_change(called) && changed.insert(written.clone()) {
            times.clear();
        }
        let count = times.entry(written).or_default();
        *count += 1;
        if *count >= by.same {
            let what = short(&called.brief(), by.long);
            return Some((format!("{what} gave the same {count} times, and nothing was changed in between."), what));
        }
    }
    None
}

/// Whether this call only lets time pass, or looks at what goes on meanwhile.
fn only_waits(called: &Called) -> bool {
    match called.name.as_str() {
        "terminal.output" => true,
        "terminal.run" => called.input.trim().strip_prefix("sleep ").is_some_and(|long| long.trim().parse::<f64>().is_ok()),
        _ => false,
    }
}

/// An error that came again after each of two different changes.
fn same_error(calls: &[Called], watching: &Watching) -> Option<(String, String)> {
    struct Known {
        by: String,
        /// The changes that did not mend it.
        tried: BTreeSet<String>,
        since: Vec<String>,
    }
    let mut known: BTreeMap<String, Known> = BTreeMap::new();
    for called in calls {
        let by = format!("{}({})", called.name, called.input);
        if let Some(error) = error_of(called) {
            let Known { tried, since, .. } = known.entry(error.clone()).or_insert_with(|| Known { by, tried: BTreeSet::new(), since: Vec::new() });
            tried.extend(since.drain(..));
            if tried.len() >= watching.mends {
                let what = short(&error, watching.long);
                return Some((format!("After {} different changes the same error came again: {what}", tried.len()), what));
            }
            continue;
        }
        // What gave the error gives it no more.
        known.retain(|_, error| error.by != by);
        if is_change(called) && !means("terminal", &called.name) {
            known.values_mut().for_each(|error| error.since.push(by.clone()));
        }
    }
    None
}

/// What an error comes to: its lines that say what is wrong, without where in a file and how long it
/// took, which any change moves. None for a call that went well.
fn error_of(called: &Called) -> Option<String> {
    let ended_badly = called.result.lines().last().is_some_and(|last| last.starts_with("[exit ") && last != "[exit 0]");
    if !called.has_failed() && !ended_badly {
        return None;
    }
    let says = |line: &&str| ["error", "exception", "fail", "panicked", "not found", "no such", "cannot", "refused"].iter().any(|word| line.to_lowercase().contains(word));
    let lines: Vec<&str> = called.result.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("[exit ")).collect();
    // (The first line begins with `error: ` whatever went wrong: it counts when it is all there is.)
    let telling: Vec<&str> = lines.iter().skip(usize::from(lines.len() > 1)).copied().filter(|line| says(&line)).collect();
    let telling = if telling.is_empty() { lines } else { telling };
    // (`error: instance 1:` is only where it was done.)
    let is_silent = telling.iter().all(|line| line.split_once(" [exit ").map_or(*line, |(before, _)| before).ends_with(':'));
    if is_silent {
        return Some(format!("{}({}) failed without a word", called.name, called.input.trim()));
    }
    Some(telling.into_iter().map(without_places).collect::<Vec<_>>().join("\n"))
}

/// A line without the numbers that only say where or how long: `line 3`, `a.py:3:7`, `0.02s`.
fn without_places(line: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    for word in line.split_whitespace() {
        let bare = word.trim_matches(|letter: char| !letter.is_alphanumeric());
        let is_number = |text: &str| !text.is_empty() && text.chars().all(|letter| letter.is_ascii_digit() || letter == '.');
        let is_time = ["ms", "s"].iter().any(|unit| bare.strip_suffix(unit).is_some_and(is_number));
        let is_line = is_number(bare) && words.last().is_some_and(|before| before.eq_ignore_ascii_case("line"));
        match () {
            _ if is_time || is_line => words.push("…".to_string()),
            _ if word.contains(':') => words.push(word.split(':').filter(|part| !is_number(part.trim_end_matches(|letter: char| !letter.is_alphanumeric()))).collect::<Vec<_>>().join(":")),
            _ => words.push(word.to_string()),
        }
    }
    words.join(" ")
}

/// (A phase that ended is work that moved. After the plan went back it no longer counts, or a circle through
/// the phases would never be seen.)
fn nothing_moves(calls: &[Called], most: usize) -> Option<(String, String)> {
    let onward = calls.iter().position(|call| call.name == "plan.back" && !call.has_failed()).unwrap_or(calls.len());
    let since = calls[..onward].iter().rposition(|call| call.name == "plan.next" && !call.has_failed()).map_or(0, |at| at + 1);
    let many = calls.len() - since;
    (many >= most).then(|| (format!("{many} calls were made, and nothing was handed in or ended by them."), many.to_string()))
}

/// The first thing changed since that is none of these files, and in none of these folders. `before`: the
/// calls before that was last said: what they changed may be put back.
fn outside(before: &[Called], since: &[Called], files: &[String]) -> Option<(String, String)> {
    let files: Vec<String> = files.iter().map(|file| plain(file)).filter(|file| !file.is_empty()).collect();
    let changes = before.iter().map(|called| (called, false)).chain(since.iter().map(|called| (called, true))).filter(|(called, _)| is_change(called));
    // What is changed, and was not put back.
    let mut open: Vec<(String, &Called, bool)> = Vec::new();
    for (called, is_new) in changes {
        let Some(path) = what_it_changes(called).map(|path| plain(&path)).filter(|path| !files.is_empty() && !is_in(&files, path)) else { continue };
        let there = open.len();
        // Only who was told of it writes a whole file to put it back.
        let is_whole = is_new && ["files.write", "app.update", "app.delete"].contains(&called.name.as_str());
        open.retain(|(other, earlier, was_new)| *other != path || !(undoes(called, earlier) || is_whole && !was_new));
        if open.len() == there {
            open.push((path, called, is_new));
        }
    }
    let (other, ..) = open.into_iter().find(|(.., is_new)| *is_new)?;
    Some((format!("{other} was changed, and this item is about {}.", files.join(", ")), other))
}

/// Whether this puts back what the earlier one did to the same thing, to the letter.
fn undoes(called: &Called, earlier: &Called) -> bool {
    let of = |called: &Called| block::parts(&called.input, 3).unwrap_or_default().into_iter().map(|part| part.text).collect::<Vec<_>>();
    match (earlier.name.as_str(), called.name.as_str()) {
        ("files.edit", "files.edit") => matches!((&of(earlier)[..], &of(called)[..]), ([_, old, new], [_, from, to]) if old == to && new == from),
        ("app.create", "app.delete") => true,
        _ => false,
    }
}

/// The file a call changes, or what of the app: `page/notes`. None for one that does not say.
pub fn what_it_changes(called: &Called) -> Option<String> {
    let of = |most: usize| block::parts(&called.input, most).unwrap_or_default().into_iter().map(|part| part.text).collect::<Vec<_>>();
    match called.name.as_str() {
        "files.write" => of(2).into_iter().next(),
        // (All three, or two blocks are read as one that does not end, and no file is known.)
        "files.edit" => of(3).into_iter().next(),
        "app.create" | "app.update" | "app.delete" => of(3).get(..2).map(|kind_and_name| kind_and_name.join("/")),
        // (The thing alone: another value of it is the same thing changed.)
        "app.set" => of(2).into_iter().next().map(|address| address.rsplit_once('#').map_or(address.clone(), |(thing, _)| thing.to_string())),
        _ => None,
    }
}

/// One file that was changed again and again, with no error in between that a change could mend.
fn more_than_one(calls: &[Called], most: usize) -> Option<(String, String)> {
    let mut times: BTreeMap<String, usize> = BTreeMap::new();
    for called in calls {
        if error_of(called).is_some() {
            times.clear();
        } else if let Some(path) = what_it_changes(called) {
            *times.entry(path).or_default() += 1;
        }
    }
    times.into_iter().find(|(_, times)| *times >= most).map(|(path, times)| (format!("{path} was changed {times} times in this round."), path))
}

fn full(messages: &[Message], most: usize) -> Option<(String, String)> {
    let summed = messages.iter().filter(|message| message.role == Role::Summary).count();
    (summed >= most).then(|| (format!("What was said no longer fitted and was summed up {summed} times."), summed.to_string()))
}

/// Its beginning, on one line: this many letters at the most.
pub fn short(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = line.chars().take(most).collect();
    if cut.len() < line.len() { format!("{cut}…") } else { cut }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::cycle::built_in;

    const MANY: usize = 40;

    /// A chat of these calls: (name, input, what came).
    fn chat(calls: &[(&str, &str, Result<&str, &str>)]) -> Vec<Message> {
        calls.iter().map(|(name, input, came)| Message::now(Role::Tool, Called::new(name, input, came.map(str::to_string).map_err(str::to_string)).write())).collect()
    }

    fn item(files: &[&str]) -> Item {
        Item { files: files.iter().map(|file| file.to_string()).collect(), ..Item::new("The page", &[1], "builder", &[], "it counts") }
    }

    fn sign(messages: &[Message]) -> Option<Sign> {
        see(messages, &item(&[]), &BTreeMap::new(), &built_in()).map(|seen| seen.sign)
    }

    const WRITE: (&str, &str, Result<&str, &str>) = ("files.write", "a.py, one", Ok("wrote a.py"));
    const AGAIN: (&str, &str, Result<&str, &str>) = ("files.write", "a.py, two", Ok("wrote a.py"));
    const RUN: (&str, &str, Result<&str, &str>) = ("terminal.run", "python3 a.py", Ok("instance 1: 3\n[exit 0]"));

    #[test]
    fn work_that_goes_well_shows_no_sign() {
        assert_eq!(sign(&chat(&[WRITE, RUN, AGAIN, RUN, ("files.open", "b.py", Ok("opened")), RUN])), None);
        assert_eq!(sign(&[]), None);
    }

    #[test]
    fn an_edit_whose_texts_are_blocks_names_its_file() {
        let edit = ("files.edit", "b.py, <<<\none, two\n>>>, <<<\nthree\n>>>", Ok("instance 1: changed b.py"));
        assert_eq!(see(&chat(&[edit]), &item(&["a.py"]), &BTreeMap::new(), &built_in()).map(|seen| seen.sign), Some(Sign::Outside));
    }

    #[test]
    fn who_makes_a_round_is_told_when_it_is_more_than_one_change_and_a_mend_is_none() {
        let round = Item { rounds: Some(crate::job::rounds::Rounds::of("ms")), ..item(&[]) };
        let sign = |item: &Item, calls: &[_]| see(&chat(calls), item, &BTreeMap::new(), &built_in()).map(|seen| (seen.sign, seen.fact));
        let third = ("files.edit", "a.py, two, three", Ok("changed a.py"));
        assert_eq!(sign(&round, &[WRITE, RUN, AGAIN, RUN, third]), Some((Sign::MoreThanOne, "a.py was changed 3 times in this round.".into())));
        assert_eq!(sign(&round, &[WRITE, AGAIN, ("terminal.run", "python3 a.py", Ok("SyntaxError: x\n[exit 1]")), third]), None);
        // As a model writes them: the texts in blocks.
        let edit = |old: &str| format!("a.py, <<<\n    {old}, x\n>>>, <<<\n    b\n>>>");
        let edits = ["one", "two", "three"].map(edit);
        assert_eq!(sign(&round, &edits.each_ref().map(|edit| ("files.edit", edit.as_str(), Ok("instance 1: changed a.py")))).map(|(sign, _)| sign), Some(Sign::MoreThanOne));
        assert_eq!(sign(&item(&[]), &[WRITE, RUN, AGAIN, RUN, third]), None, "of what is made once nothing is said");
    }

    #[test]
    fn one_call_with_one_result_three_times_is_a_circle_unless_something_new_was_changed() {
        let look = ("files.open", "a.py", Ok("opened a.py"));
        assert_eq!(sign(&chat(&[look, look])), None);
        // Not one after the other: the engine itself sees only that.
        let (list, seen) = (("terminal.output", "web", Ok("waits")), chat(&[look, ("terminal.output", "web", Ok("waits")), look, ("terminal.output", "web", Ok("waits")), look]));
        assert_eq!(see(&seen, &item(&[]), &BTreeMap::new(), &built_in()), Some(Seen { sign: Sign::SameResult, fact: "files.open(a.py) → opened a.py gave the same 3 times, and nothing was changed in between.".into(), what: "files.open(a.py) → opened a.py".into() }));
        assert_eq!(sign(&chat(&[look, list, look, WRITE, look])), None);
        assert_eq!(sign(&chat(&[look, WRITE, look, WRITE, look, WRITE, look])), Some(Sign::SameResult), "the same text written again changes nothing");
        // What the engine adds to the third is no part of its result.
        let mut told = chat(&[look, look, look]);
        told[2].words += &format!("{TOLD_SAME}3 times running. Once more will not change it: try something else.)");
        assert_eq!(sign(&told), Some(Sign::SameResult));
    }

    #[test]
    fn an_error_that_two_different_changes_did_not_mend_is_a_wrong_belief() {
        let failed = |line: u32| Called::new("terminal.run", "python3 a.py", Err(format!("instance 1: Traceback (most recent call last):\n  File \"a.py\", line {line}, in <module>\nTypeError: can only join an iterable\n[exit 1]"))).write();
        let work = |changes: &[(&str, &str, Result<&str, &str>)]| {
            let mut messages = vec![Message::now(Role::Tool, failed(3))];
            for (n, change) in changes.iter().enumerate() {
                messages.extend(chat(&[*change]));
                messages.push(Message::now(Role::Tool, failed(n as u32 + 4)));
            }
            messages
        };
        assert_eq!(sign(&work(&[WRITE])), None);
        assert_eq!(sign(&work(&[WRITE, WRITE])), None, "the same change twice is one");
        let seen = see(&work(&[WRITE, AGAIN]), &item(&[]), &BTreeMap::new(), &built_in()).unwrap();
        assert_eq!((seen.sign, seen.fact.as_str()), (Sign::SameError, "After 2 different changes the same error came again: TypeError: can only join an iterable"));
        // One that was mended in between, and another error, are no sign.
        let mended = [work(&[WRITE]), chat(&[RUN, AGAIN]), work(&[])].concat();
        assert_eq!(sign(&mended), None);
        let another = [work(&[WRITE]), chat(&[AGAIN, ("terminal.run", "python3 a.py", Err("instance 1: x\nNameError: b\n[exit 1]"))])].concat();
        assert_eq!(sign(&another), None);
    }

    #[test]
    fn an_error_is_the_same_wherever_it_stands_and_another_when_its_numbers_say_another_thing() {
        let of = |words: &str| error_of(&Called::new("terminal.run", "t", Err(format!("instance 1: \n{words}\n[exit 1]"))));
        assert_eq!(of("error[E0308]: mismatched types a.rs:3:7"), of("error[E0308]: mismatched types a.rs:12:1"));
        assert_eq!(of("FAILED in 0.02s"), of("FAILED in 1.4s"));
        assert_ne!(of("AssertionError: 1 != 2"), of("AssertionError: 3 != 2"));
        assert_eq!(error_of(&Called::new("terminal.run", "t", Ok("0 errors\n[exit 0]".into()))), None);
    }

    #[test]
    fn many_calls_with_nothing_handed_in_are_looked_at_and_counted_anew_after_that() {
        let work: Vec<Message> = (0..MANY).flat_map(|n| chat(&[("files.open", &format!("{n}.py"), Ok("opened"))])).collect();
        assert_eq!(sign(&work[1..]), None);
        assert_eq!(sign(&work), Some(Sign::NothingMoves));
        let since = [(Sign::NothingMoves, work.len())].into();
        assert_eq!(see(&work, &item(&[]), &since, &built_in()), None);
        assert_eq!(see(&[work.clone(), work.clone()].concat(), &item(&[]), &since, &built_in()).map(|seen| seen.sign), Some(Sign::NothingMoves));
        let ended = |came| chat(&[("plan.next", "it runs", came)]);
        assert_eq!(sign(&[work.clone(), ended(Ok("build is done"))].concat()), None, "a phase ended: it moves");
        assert_eq!(sign(&[chat(&[("plan.back", "build, it is wrong", Ok("back"))]), work.clone(), ended(Ok("build is done"))].concat()), Some(Sign::NothingMoves), "it went back: a circle is seen");
        assert_eq!(sign(&[work, ended(Err("still open"))].concat()), Some(Sign::NothingMoves));
    }

    #[test]
    fn what_is_changed_outside_of_the_items_files_is_named_and_what_is_only_read_is_not() {
        let see = |files: &[&str], call: (&str, &str, Result<&str, &str>)| see(&chat(&[call]), &item(files), &BTreeMap::new(), &built_in()).map(|seen| seen.fact);
        let write = |path: &'static str| ("files.write", path, Ok("wrote"));
        assert_eq!(see(&["src", "app.py"], write("./src/a.py, x")), None);
        assert_eq!(see(&["./src/"], write("src2/a.py, x")).unwrap(), "src2/a.py was changed, and this item is about src.");
        assert_eq!(see(&["app.py"], ("files.edit", "b.py, one, two", Ok("changed"))).unwrap(), "b.py was changed, and this item is about app.py.");
        assert_eq!(see(&["app.py"], ("files.edit", "b.py, one, two", Err("not in it"))), None);
        assert_eq!(see(&["app.py"], ("files.open", "b.py", Ok("opened"))), None);
        assert_eq!(see(&[], write("b.py, x")), None, "nobody said what it is about");
        assert_eq!(see(&["page/notes"], ("app.update", "page, notes, <<<\nx, y\n>>>", Ok("kept"))), None);
        assert!(see(&["page/notes"], ("app.create", "theme, Sea, x", Ok("kept"))).unwrap().starts_with("theme/Sea was changed"));
        assert_eq!(see(&["theme/Sea"], ("app.set", "theme/Sea#dark.color-accent, #112233", Ok("set"))), None);
        assert!(see(&["page/notes"], ("app.set", "theme/Sea#dark.color-accent, #112233", Ok("set"))).unwrap().starts_with("theme/Sea was changed"));
    }

    #[test]
    fn waiting_for_what_goes_on_by_itself_is_no_circle() {
        let sleep = ("terminal.run", "sleep 4", Ok("instance 1: \n[exit 0]"));
        let output = |came: &'static str| ("terminal.output", "web", Ok(came));
        assert_eq!(sign(&chat(&[sleep, output("1 of 9"), sleep, output("4 of 9"), sleep, output("9 of 9")])), None);
        assert_eq!(sign(&chat(&[output("Compiling"), output("Compiling"), output("Compiling")])), None);
        // A look that shows another thing: something moved, whoever moved it.
        let (page, file) = (|came: &'static str| ("preview.look", "/", Ok(came)), ("files.open", "a.py", Ok("opened a.py")));
        assert_eq!(sign(&chat(&[file, page("Loading"), file, page("Hello"), file])), None);
        assert_eq!(sign(&chat(&[file, page("Loading"), file, page("Loading"), file])), Some(Sign::SameResult));
        let many: Vec<_> = (0..MANY).map(|_| sleep).collect();
        assert_eq!(sign(&chat(&many)), Some(Sign::NothingMoves), "one that waits for ever is seen all the same");
    }

    #[test]
    fn what_was_changed_outside_and_is_put_back_is_no_second_change_outside() {
        let edit = |input: &'static str| ("files.edit", input, Ok("changed b.py"));
        let about = |calls: &[(&str, &str, Result<&str, &str>)], after: usize| see(&chat(calls), &item(&["app.py"]), &[(Sign::Outside, after)].into(), &built_in()).map(|seen| seen.sign);
        assert_eq!(about(&[edit("b.py, one, two")], 0), Some(Sign::Outside));
        assert_eq!(about(&[edit("b.py, one, two"), edit("b.py, two, one")], 1), None);
        assert_eq!(about(&[edit("b.py, one, two"), edit("b.py, two, one")], 0), None, "nor before anybody said so");
        assert_eq!(about(&[edit("b.py, one, two"), edit("b.py, two, three")], 1), Some(Sign::Outside));
        assert_eq!(about(&[edit("b.py, one, two"), edit("b.py, two, one"), edit("b.py, one, two")], 1), Some(Sign::Outside), "and changed again");
        let write = |input: &'static str| ("files.write", input, Ok("wrote b.py"));
        assert_eq!(about(&[write("b.py, new"), write("b.py, as it was")], 1), None, "a whole file is put back by writing it once more");
        assert_eq!(about(&[write("b.py, new"), write("b.py, as it was"), write("b.py, newer")], 1), Some(Sign::Outside));
        assert_eq!(about(&[write("b.py, new"), write("c.py, x")], 1), Some(Sign::Outside));
        assert_eq!(about(&[("app.create", "page, notes, x", Ok("kept")), ("app.delete", "page, notes", Ok("gone"))], 1), None);
    }

    #[test]
    fn commands_that_fail_without_a_word_have_no_error_in_common() {
        let silent = |command: &'static str| ("terminal.run", command, Err("instance 1: \n[exit 1]"));
        assert_eq!(sign(&chat(&[silent("grep -q x a.py"), WRITE, silent("grep -q x a.py"), AGAIN, silent("test -f b.py")])), None);
        let seen = see(&chat(&[silent("grep -q x a.py"), WRITE, silent("grep -q x a.py"), AGAIN, silent("grep -q x a.py")]), &item(&[]), &BTreeMap::new(), &built_in()).unwrap();
        assert_eq!((seen.sign, seen.fact.as_str()), (Sign::SameError, "After 2 different changes the same error came again: terminal.run(grep -q x a.py) failed without a word"));
    }

    #[test]
    fn a_prompt_that_was_full_twice_carries_too_much() {
        let summed = Message::now(Role::Summary, "In place of the first 4 messages: …");
        assert_eq!(sign(std::slice::from_ref(&summed)), None);
        assert_eq!(sign(&[summed.clone(), summed]), Some(Sign::Full));
    }

    #[test]
    fn a_claim_is_shown_only_by_a_call_that_went_well_and_is_about_the_work() {
        let called = |name: &str, came: Result<&str, &str>| Called::new(name, "x", came.map(str::to_string).map_err(str::to_string));
        assert!(showed(&[called("terminal.run", Ok("[exit 0]"))]));
        assert!(!showed(&[called("terminal.run", Err("[exit 1]")), called("plan.done", Ok("done")), called("quest.item", Ok("…"))]));
    }

    /// Whatever goes wrong, and however often, it ends in something that is not tried again.
    #[test]
    fn every_sign_has_a_first_answer_and_an_end() {
        use Sign::*;
        assert!((0..9).all(|times| matches!(first(&built_in(), NothingMoves, times), First::Nudge(_))), "many steps alone never end an item");
        for sign in [SameResult, SameError, Outside, OnlySaid, Full, NoAnswer] {
            assert!(!matches!(first(&built_in(), sign, 0), First::GiveUp | First::Person), "{sign:?}");
            assert!((2..9).all(|times| matches!(first(&built_in(), sign, times), First::GiveUp | First::Person)), "{sign:?}");
        }
    }
}
