//! rounds.rs: an item whose number is to get better, round by round. A model makes each round; whether it is better,
//! which is the best and when it is enough is decided here, from what the measure gave.
//!
//! ```text
//!   the measure is made and tried ─► round 0: as it is now, measured ─► round 1, in a copy of the best ─► measured
//!                                                                          ▲                                 │
//!                       better than the best by more than the runs differ, │ and by the least gain: kept ◄───┤
//!                                                             not better:  └── put aside ◄───────────────────┘
//!   the number wanted is reached, or some rounds in a row without gain ─► the best is tried ─► right: into the main folder
//!                                                       found wrong: back to the one kept before it, and on
//! ```
//!
//! What is next is read from this record alone, and each step can be done twice: the app may be closed in the middle
//! of any. The copies, and running the measure, are in `quest/rounds.rs`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::parts::COMMITTED;
use super::{Item, Job, State, said};

/// The measure, from the folder: a program that writes one number as its last line.
pub const MEASURE: &str = "sh measure/run.sh";
/// The folder it is in, with all that it needs.
pub const MEASURE_IN: &str = "measure";

/// The rounds of one item.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rounds {
    /// What the number is: `ms until the page is open`.
    pub number: String,
    /// More of it is better; else less.
    #[serde(default)]
    pub is_more_better: bool,
    /// The number they want; none: as good as it gets.
    #[serde(default)]
    pub wanted: Option<f64>,
    /// The item that made the measure; 0: none of this job.
    #[serde(default)]
    pub measured_by: usize,
    /// The measure's files, as they were when it was found right: written anew before each run, so that no round changes
    /// what it is judged by.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// Each round. The first is how it was before.
    #[serde(default)]
    pub each: Vec<Round>,
    /// The round whose work the main folder has.
    #[serde(default)]
    pub main: usize,
    /// What is taken into the main folder, written down before it is begun, and done to its end.
    #[serde(default)]
    pub taking: Option<Taking>,
    /// The copy of the round that is made now is there, whole.
    #[serde(default)]
    pub is_there: bool,
    /// What who made it says of it: it waits to be measured.
    #[serde(default)]
    pub made: Option<String>,
    /// Rounds without gain are counted from this one on.
    #[serde(default)]
    pub counted_from: usize,
    /// The best was found wrong: the next one only has to be right, and no worse.
    #[serde(default)]
    pub is_mending: bool,
    /// From `shapes/round-by-round.md`, as it was when this round began.
    #[serde(default)]
    pub least_gain: u32,
    #[serde(default)]
    pub again: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Taking {
    pub round: usize,
    /// Another changed the folder while the rounds were made: what was tried is not what is there.
    pub is_beside: bool,
    /// Something was committed to git in its copy.
    pub is_committed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Round {
    /// The round it was made from.
    pub from: usize,
    pub did: String,
    /// What each run of the measure gave; none: it could not be measured, so it has no number.
    #[serde(default)]
    pub runs: Vec<f64>,
    pub came: Came,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Came {
    Kept,
    NotBetter,
    /// It was not measured, or gave no number, and why.
    PutAside(String),
    /// It was kept, and then found wrong or sent back.
    Wrong(String),
}

impl Round {
    /// The middle one of its runs.
    pub fn number(&self) -> Option<f64> {
        sorted(&self.runs).get(self.runs.len() / 2).copied()
    }

    /// How far apart the middle half of its runs lies: one slow run says nothing.
    fn spread(&self) -> f64 {
        let runs = sorted(&self.runs);
        let last = runs.len().saturating_sub(1);
        runs.get(last - last / 4).zip(runs.get(last / 4)).map_or(0., |(high, low)| high - low)
    }
}

fn sorted(runs: &[f64]) -> Vec<f64> {
    let mut runs = runs.to_vec();
    runs.sort_by(f64::total_cmp);
    runs
}

/// A number as a person reads it: `1480`, `12.3`, `0.0417`.
pub fn shown(number: f64) -> String {
    let places = if number == 0. { 0 } else { (2 - number.abs().log10().floor() as i32).clamp(0, 9) as usize };
    let words = format!("{number:.places$}");
    if words.contains('.') { words.trim_end_matches('0').trim_end_matches('.').to_string() } else { words }
}

impl Rounds {
    pub fn of(number: &str) -> Rounds {
        Rounds { number: number.to_string(), ..Rounds::default() }
    }

    /// The last one that was kept and not found wrong.
    pub fn best(&self) -> usize {
        self.each.iter().rposition(|round| round.came == Came::Kept).unwrap_or(0)
    }

    pub fn number_of(&self, round: usize) -> Option<f64> {
        self.each.get(round)?.number()
    }

    pub fn is_reached(&self) -> bool {
        self.number_of(self.best()).zip(self.wanted).is_some_and(|(number, wanted)| if self.is_more_better { number >= wanted } else { number <= wanted })
    }

    /// Nothing was made yet, or what was made waits for its number.
    fn waits_for_its_number(&self) -> bool {
        self.each.is_empty() || self.made.is_some()
    }

    /// By how much this one is better than the best, less what may only be chance.
    fn gain(&self, round: &Round) -> Option<(f64, f64)> {
        let best = &self.each[self.best()];
        let (number, before) = (round.number()?, best.number()?);
        let least = best.spread().max(round.spread()).max(before.abs() * f64::from(self.least_gain) / 100.);
        Some((if self.is_more_better { number - before } else { before - number }, least))
    }

    /// The next round is there, however it came.
    fn add(&mut self, runs: Vec<f64>, aside: Option<String>, did: &str, at: &str) {
        let mut round = Round { from: self.best(), did: did.to_string(), runs, came: Came::NotBetter, at: at.to_string() };
        round.came = match aside {
            Some(why) => Came::PutAside(why),
            None if self.each.is_empty() => Came::Kept,
            None => match self.gain(&round) {
                Some((gain, least)) if if self.is_mending { gain >= -least } else { gain > least } => Came::Kept,
                Some(_) => Came::NotBetter,
                None => Came::PutAside("the measure gave no number".to_string()),
            },
        };
        // (How it was before mends nothing.)
        self.is_mending &= round.came != Came::Kept || self.each.is_empty();
        self.each.push(round);
        (self.made, self.is_there) = (None, false);
    }

    /// Whether no other round is made.
    fn is_enough(&self) -> bool {
        let best = self.best();
        let without_gain = self.each.len() - (best + 1).max(self.counted_from).min(self.each.len());
        without_gain >= self.again.max(1) as usize || (best >= self.counted_from && self.is_reached())
    }

    /// The best is wrong, for this reason: what was kept before it is the best again.
    fn best_is_wrong(&mut self, why: &str) {
        let best = self.best();
        if best > 0 {
            self.each[best].came = Came::Wrong(why.to_string());
        }
        (self.counted_from, self.is_mending, self.made, self.is_there) = (self.each.len().max(1), true, None, false);
    }

    /// The same work begins anew from what the main folder has, once all has ended.
    pub(super) fn anew(self) -> Rounds {
        Rounds { measured_by: 0, each: Vec::new(), main: 0, taking: None, is_there: false, made: None, counted_from: 1, is_mending: true, ..self }
    }

    /// The rounds that the best stands on, the first first.
    pub fn led_to_the_best(&self) -> Vec<usize> {
        let mut found = vec![self.best()];
        while let Some(round) = found.last().filter(|round| **round > 0).map(|round| self.each[*round].from) {
            found.push(round);
        }
        found.retain(|round| *round > 0);
        found.reverse();
        found
    }

    /// A line for each round: its number, and what became of it.
    pub fn told(&self) -> Vec<String> {
        let line = |(at, round): (usize, &Round)| {
            let number = round.number().map_or("no number".to_string(), shown);
            let came = match &round.came {
                _ if at == 0 => return format!("Before: {number}"),
                Came::Kept => "kept".to_string(),
                Came::NotBetter => "not better, put aside".to_string(),
                Came::PutAside(why) => format!("put aside: {why}"),
                Came::Wrong(why) => format!("found wrong, put aside: {why}"),
            };
            format!("Round {at}, made from {}: {number}, {came}. It was: {}", if round.from == 0 { "what was there before".to_string() } else { format!("round {}", round.from) }, round.did)
        };
        self.each.iter().enumerate().map(line).collect()
    }

    /// What came of them: the best, how it was, and what was wanted.
    pub fn summed_up(&self) -> String {
        let best = self.best();
        let number = |round: usize| self.number_of(round).map_or("no number".to_string(), shown);
        let wanted = self.wanted.map_or(String::new(), |wanted| format!("; {} was wanted, and {}", shown(wanted), if self.is_reached() { "it is reached" } else { "it was not reached" }));
        let first = match best {
            0 => format!("it is as it was, {}", number(0)),
            best => format!("round {best} is the best, {} where it was {}", number(best), number(0)),
        };
        format!("{}: {first}{wanted}. {} rounds were made.", self.number, self.each.len().saturating_sub(1))
    }
}

impl Item {
    /// What the main folder is to have of it now, where that is another round than it has, or was begun to be taken in.
    pub fn to_take_in(&self) -> Option<usize> {
        let rounds = self.rounds.as_ref()?;
        if let Some(taking) = &rounds.taking {
            return Some(taking.round);
        }
        let best = rounds.best();
        let is_settled = match self.state {
            State::Done { .. } | State::NotTried { .. } => true,
            // (One that waits for the person keeps the best for when they have answered.)
            State::Stuck { .. } => best == 0,
            _ => false,
        };
        (is_settled && rounds.main != best).then_some(best)
    }

    /// Its best round is to be in the main folder, and is not.
    pub(super) fn is_to_be_taken_in(&self) -> bool {
        self.to_take_in().is_some()
    }

    /// What is done of it is where the others find it.
    pub(super) fn is_in_main(&self) -> bool {
        self.to_take_in().is_none()
    }

    /// No other round, or one more: as the record says now.
    fn goes_on(&mut self) {
        let Some(rounds) = &self.rounds else { return };
        self.state = match rounds.best() {
            _ if !rounds.is_enough() => State::Open,
            0 if !rounds.is_reached() || rounds.is_mending => State::Stuck { why: "no round was better than what was there".to_string() },
            _ => State::ToBeTried { did: rounds.summed_up() },
        };
    }

    /// Of an item with rounds: this one is over with no number.
    pub(super) fn round_is_over(&mut self, why: &str, at: &str) {
        let Some(rounds) = &mut self.rounds else { return };
        rounds.add(Vec::new(), Some(why.to_string()), "it was not handed in", at);
        self.goes_on();
    }

    /// The best is not right: the rounds go on from the one before it. After `most` times no more are made, and what is
    /// left of them is tried.
    pub(super) fn best_is_wrong(&mut self, why: &str, is_last: bool) {
        let Some(rounds) = &mut self.rounds else { return };
        rounds.best_is_wrong(why);
        self.state = match rounds.best() {
            _ if !is_last => State::Open,
            0 => State::Stuck { why: why.to_string() },
            _ => State::ToBeTried { did: rounds.summed_up() },
        };
    }

    /// The person wants no more rounds: the best there is, where one was better.
    fn ends_with_the_best(&mut self) {
        if let Some(rounds) = self.rounds.as_ref().filter(|rounds| rounds.best() > 0) {
            self.state = State::ToBeTried { did: rounds.summed_up() };
        }
    }
}

impl Job {
    pub(super) fn waits_for_its_number(&self, n: usize) -> bool {
        self.items[n - 1].rounds.as_ref().is_some_and(Rounds::waits_for_its_number)
    }

    fn rounds(&mut self, n: usize) -> Result<&mut Rounds, String> {
        self.item(n)?.rounds.as_mut().ok_or_else(|| format!("item {n} has no rounds"))
    }

    /// The round that begins has its copy, and goes by these numbers.
    pub fn round_is_there(&mut self, n: usize, least_gain: u32, again: u32) -> Result<(), String> {
        let rounds = self.rounds(n)?;
        (rounds.is_there, rounds.least_gain, rounds.again) = (true, least_gain, again);
        Ok(())
    }

    /// The measure is there, tried and found right: these are its files from now on.
    pub fn measure_is(&mut self, n: usize, files: BTreeMap<String, String>) -> Result<(), String> {
        self.rounds(n)?.files = files;
        Ok(())
    }

    /// What the measure gave for what is there now, or why it gave nothing. The one before all rounds needs a number:
    /// without it the measure goes back to who made it, `most` times.
    pub fn measured(&mut self, n: usize, came: Result<Vec<f64>, String>, at: &str, most: u32) -> Result<(), String> {
        if !self.waits_for_its_number(n) {
            return Err(format!("item {n} has nothing to be measured"));
        }
        let rounds = self.rounds(n)?;
        let measured_by = rounds.measured_by;
        match came {
            Err(why) if rounds.each.is_empty() => {
                rounds.files.clear();
                return self.has_no_measure(n, measured_by, &why, most);
            }
            came => {
                let did = rounds.made.clone().unwrap_or_default();
                let aside = came.as_ref().err().cloned();
                rounds.add(came.unwrap_or_default(), aside, &did, at);
            }
        }
        self.items[n - 1].goes_on();
        Ok(())
    }

    fn has_no_measure(&mut self, n: usize, measured_by: usize, why: &str, most: u32) -> Result<(), String> {
        let why = format!("The measure gave no number for what is there now. {why}");
        let Some(measure) = measured_by.checked_sub(1).and_then(|at| self.items.get_mut(at)) else {
            self.items[n - 1].state = State::Stuck { why };
            return Ok(());
        };
        measure.told.push(why.clone());
        measure.wrong += 1;
        measure.was = None;
        measure.state = if measure.wrong > most { State::Stuck { why } } else { State::Open };
        Ok(())
    }

    /// This round is to come into the main folder now. It does not where the person sent the item back while it was compared.
    pub fn takes_in(&mut self, n: usize, taking: Taking) -> Result<(), String> {
        let item = self.item(n)?;
        if item.to_take_in() == Some(taking.round) {
            item.rounds.as_mut().expect("it has rounds").taking = Some(taking);
        }
        Ok(())
    }

    /// The main folder has what was taken in, whatever became of the item meanwhile. `beside`: where what was in the way of
    /// it is kept. Where another had changed the folder it is tried again.
    pub fn is_taken_in(&mut self, n: usize, beside: Option<String>) -> Result<(), String> {
        let item = self.item_also_stopped(n)?;
        let rounds = item.rounds.as_mut().ok_or_else(|| format!("item {n} has no rounds"))?;
        let taking = rounds.taking.take().ok_or_else(|| format!("item {n} has nothing to take in"))?;
        rounds.main = taking.round;
        item.does_not_see(beside.into_iter().chain(taking.is_committed.then(|| COMMITTED.to_string())).collect());
        if taking.is_beside {
            item.is_tried_again("Others changed files of the folder while the rounds were made. Is it still right with those?");
        }
        Ok(())
    }

    /// The person leaves a stuck one as it is: where a round was better, that is what comes of it.
    pub fn left_with_the_best(&mut self, n: usize) -> Result<(), String> {
        let item = self.item(n)?;
        if matches!(item.state, State::Stuck { .. }) {
            item.ends_with_the_best();
        }
        Ok(())
    }

    /// Rounds are judged by a measure that is there: it can no longer be made another way.
    pub fn is_measured_by(&self, n: usize) -> Result<(), String> {
        let is_it = |item: &&Item| item.rounds.as_ref().is_some_and(|rounds| rounds.measured_by == n && !rounds.each.is_empty());
        match self.numbered().find(|(_, item)| is_it(item)) {
            Some((other, _)) => Err(format!("item {n} is what the rounds of item {other} were measured with: say it of item {other}")),
            None => Ok(()),
        }
    }
}

/// These items as they were written, with the measure of each that has rounds before it, as an item of its own: another
/// tries it before anything is judged by it. `first`: the number of the first of them.
pub fn with_measures(items: Vec<Item>, first: usize) -> Result<Vec<Item>, String> {
    let (mut all, mut place): (Vec<Item>, Vec<usize>) = (Vec::new(), Vec::new());
    for (at, mut item) in items.into_iter().enumerate() {
        for needs in item.needs.iter_mut().filter(|needs| **needs >= first) {
            *needs = *place.get(*needs - first).ok_or_else(|| format!("item {}: it can need only items before it", first + at))?;
        }
        if let Some(rounds) = &mut item.rounds {
            let number = said("what is measured", &rounds.number)?;
            let measured_by = first + all.len();
            let done_when = format!("`{MEASURE}`, run in the folder, ends with a line that is nothing but one number: {number}. It measures what is there now, twice gives nearly the same, and ends with an error where what it measures gives a wrong result. All it needs is in {MEASURE_IN}/, as text files of its own, and nothing else is changed");
            all.push(Item { needs: item.needs.clone(), files: vec![MEASURE_IN.to_string()], tried_by: item.tried_by.clone(), ..Item::new(&format!("A way to measure it: {number}"), &item.from, &item.role, &[], &done_when) });
            rounds.measured_by = measured_by;
            item.needs.push(measured_by);
        }
        place.push(first + all.len());
        all.push(item);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ran, roles};
    use super::super::{Next, change, start};
    use super::*;
    use crate::tests::store;

    /// One item with rounds, whose measure is made and tried. A least gain of 2 percent, and three without gain end it.
    fn job(wanted: Option<f64>) -> Job {
        let mut item = Item::new("Faster", &[1], "builder", &[], "it is fast");
        item.rounds = Some(Rounds { wanted, ..Rounds::of("ms") });
        let mut job = start(&store(), "shop", "Make it faster.", with_measures(vec![item], 1).unwrap(), &[], &roles()).unwrap();
        super::super::tests::closed(&mut job, 1);
        job.measure_is(2, BTreeMap::from([("measure/run.sh".to_string(), "echo 1".to_string())])).unwrap();
        job
    }

    fn gave(job: &mut Job, runs: &[f64]) {
        assert_eq!(job.next(), Some(Next::Measure(2)));
        job.measured(2, Ok(runs.to_vec()), "now", 2).unwrap();
        // What is next stands in the record alone: read again it is the same.
        let again: Job = serde_json::from_str(&serde_json::to_string(&*job).unwrap()).unwrap();
        assert_eq!(again.next(), job.next());
    }

    fn round(job: &mut Job, runs: &[f64]) {
        assert_eq!(job.next(), Some(Next::Do(2)));
        job.round_is_there(2, 2, 3).unwrap();
        job.is_told(2);
        job.begin(2).unwrap();
        job.did(2, "builder", "one thing").unwrap();
        gave(job, runs);
    }

    fn rounds(job: &Job) -> &Rounds {
        job.items[1].rounds.as_ref().unwrap()
    }

    fn taken_in(job: &mut Job) {
        let round = job.items[1].to_take_in().unwrap();
        job.takes_in(2, Taking { round, ..Taking::default() }).unwrap();
        job.is_taken_in(2, None).unwrap();
    }

    fn right(job: &mut Job) {
        job.is_told(2);
        job.right(2, "tester", "it is fast", &ran("[exit 0]")).unwrap();
    }

    #[test]
    fn a_measure_is_an_item_of_its_own_before_the_one_it_measures_and_the_numbers_follow() {
        let mut second = Item::new("Faster", &[1], "builder", &[1], "it is fast");
        second.rounds = Some(Rounds::of("ms"));
        let items = with_measures(vec![Item::new("It", &[1], "builder", &[], "it runs"), second, Item::new("Docs", &[1], "builder", &[1, 2], "they are there")], 1).unwrap();
        let needs: Vec<(&str, &[usize])> = items.iter().map(|item| (item.what.as_str(), &item.needs[..])).collect();
        assert_eq!(needs, [("It", &[][..]), ("A way to measure it: ms", &[1]), ("Faster", &[1, 2]), ("Docs", &[1, 3])]);
        assert_eq!((items[1].files.as_slice(), items[2].rounds.as_ref().unwrap().measured_by), (&["measure".to_string()][..], 2));
        // Added to a list that is there: what was there before keeps its number.
        let mut added = Item::new("Smaller", &[1], "builder", &[2], "it is small");
        added.rounds = Some(Rounds::of("bytes"));
        let added = with_measures(vec![added], 5).unwrap();
        assert_eq!((added[0].needs.as_slice(), added[1].needs.as_slice()), (&[2][..], &[2, 5][..]));
        assert!(with_measures(vec![Item::new("It", &[1], "builder", &[2], "x"), Item::new("B", &[1], "builder", &[], "x")], 1).unwrap_err().contains("only items before it"));
    }

    #[test]
    fn a_round_is_kept_only_when_it_is_better_by_more_than_the_runs_differ_and_by_the_least_gain() {
        let mut job = job(None);
        // (One slow run of five says nothing of how far they differ.)
        gave(&mut job, &[100., 101., 99., 104., 400.]);
        assert_eq!((rounds(&job).number_of(0), rounds(&job).each[0].spread()), (Some(101.), 4.));
        round(&mut job, &[98., 98., 98., 98., 98.]);
        assert_eq!((rounds(&job).each[1].came.clone(), rounds(&job).best()), (Came::NotBetter, 0));
        round(&mut job, &[90., 91., 90., 90., 90.]);
        assert_eq!((rounds(&job).each[2].came.clone(), rounds(&job).best()), (Came::Kept, 2));
        // The runs agree to the letter, and the gain is one percent.
        round(&mut job, &[89.1; 5]);
        assert_eq!((rounds(&job).each[3].came.clone(), rounds(&job).best()), (Came::NotBetter, 2));
        assert_eq!(rounds(&job).each[3].from, 2);
        assert_eq!(rounds(&job).led_to_the_best(), [2]);
    }

    #[test]
    fn more_is_better_where_it_was_said() {
        let mut job = job(Some(9.));
        job.items[1].rounds.as_mut().unwrap().is_more_better = true;
        gave(&mut job, &[4.]);
        round(&mut job, &[3.]);
        assert_eq!(rounds(&job).best(), 0);
        round(&mut job, &[9.]);
        assert_eq!((rounds(&job).best(), job.next()), (2, Some(Next::Try(2))));
    }

    #[test]
    fn the_third_time_without_gain_ends_it_with_the_best_and_rounds_that_get_better_have_no_end() {
        let mut job = job(Some(1.));
        gave(&mut job, &[1000.]);
        for number in (1..=30).map(|n| 1000. - f64::from(n) * 30.) {
            round(&mut job, &[number]);
        }
        assert_eq!((rounds(&job).best(), job.next()), (30, Some(Next::Do(2))));
        round(&mut job, &[100.]);
        // One that gave no number counts as one without gain, and has none.
        job.round_is_there(2, 2, 3).unwrap();
        job.begin(2).unwrap();
        job.gave_up_round(2, "builder", "it went in circles", "now").unwrap();
        assert_eq!((rounds(&job).each[32].number(), job.next()), (None, Some(Next::Do(2))));
        round(&mut job, &[100.]);
        assert_eq!((rounds(&job).best(), job.next()), (30, Some(Next::Try(2))));
        let State::ToBeTried { did } = &job.items[1].state else { panic!("it is tried") };
        assert_eq!(did, "ms: round 30 is the best, 100 where it was 1000; 1 was wanted, and it was not reached. 33 rounds were made.");
    }

    #[test]
    fn the_best_is_done_only_once_it_was_tried_and_is_in_the_main_folder() {
        let mut job = job(Some(50.));
        gave(&mut job, &[100.]);
        round(&mut job, &[40.]);
        assert_eq!(job.next(), Some(Next::Try(2)), "the number is reached");
        right(&mut job);
        assert_eq!((job.next(), job.is_closed(2)), (Some(Next::TakeIn(2)), false));
        assert!(job.clone().end("done").is_err());
        taken_in(&mut job);
        assert_eq!((job.next(), job.is_closed(2), rounds(&job).main), (None, true, 1));
        assert!(job.is_taken_in(2, None).is_err(), "once");
    }

    #[test]
    fn a_best_that_is_found_wrong_goes_back_to_the_one_kept_before_it() {
        let mut job = job(Some(50.));
        gave(&mut job, &[100.]);
        round(&mut job, &[70.]);
        round(&mut job, &[40.]);
        job.wrong(2, "tester", "the sum is off", 2).unwrap();
        assert_eq!((rounds(&job).best(), rounds(&job).each[2].came.clone(), job.next()), (1, Came::Wrong("the sum is off".into()), Some(Next::Do(2))));
        assert_eq!(job.items[1].told, ["the sum is off"]);
        // What mends it is no faster: it is right, and that is what it is for.
        round(&mut job, &[70.]);
        assert_eq!((rounds(&job).best(), rounds(&job).each[3].from), (3, 1));
        for _ in 0..3 {
            round(&mut job, &[70.]);
        }
        assert_eq!(job.next(), Some(Next::Try(2)));
        // Wrong too often: no more rounds, and what is left of them is tried.
        job.wrong(2, "tester", "still off", 1).unwrap();
        assert_eq!((rounds(&job).best(), job.next()), (1, Some(Next::Try(2))));
        job.wrong(2, "tester", "off as well", 1).unwrap();
        assert!(matches!(job.items[1].state, State::Stuck { .. }) && job.next().is_none());
    }

    #[test]
    fn one_that_was_taken_in_and_is_found_wrong_later_is_put_back() {
        let mut job = job(Some(50.));
        gave(&mut job, &[100.]);
        round(&mut job, &[40.]);
        right(&mut job);
        taken_in(&mut job);
        job.doubt(2, "is the sum right?").unwrap();
        job.wrong(2, "tester", "the sum is off", 0).unwrap();
        assert_eq!((rounds(&job).best(), job.next()), (0, Some(Next::TakeIn(2))));
        taken_in(&mut job);
        assert_eq!((rounds(&job).main, job.next(), job.stuck().len()), (0, None, 1));
    }

    #[test]
    fn without_any_gain_it_is_told_as_not_done() {
        let mut job = job(None);
        gave(&mut job, &[100.]);
        for _ in 0..3 {
            round(&mut job, &[100.]);
        }
        assert_eq!((job.next(), job.stuck()), (None, vec![(2, "no round was better than what was there".to_string())]));
    }

    #[test]
    fn a_measure_that_gives_no_number_goes_back_to_who_made_it_and_then_to_nobody() {
        let mut job = job(None);
        for _ in 0..2 {
            job.measured(2, Err("run.sh: no such file".into()), "now", 1).unwrap();
            if job.next() == Some(Next::Do(1)) {
                assert!(job.items[0].told[0].contains("run.sh: no such file") && rounds(&job).files.is_empty());
                super::super::tests::closed(&mut job, 1);
            }
        }
        assert_eq!((job.next(), job.stuck().len()), (None, 2));
    }

    #[test]
    fn what_was_measured_with_a_measure_keeps_it() {
        let mut job = job(None);
        gave(&mut job, &[100.]);
        assert!(job.send_back(1, "it lies", "now").unwrap_err().contains("item 2"));
        assert!(job.doubt(1, "does it lie?").unwrap_err().contains("item 2"));
        assert!(job.split(2, vec![Item::new("a", &[1], "builder", &[], "x"), Item::new("b", &[1], "builder", &[], "x")], "large").is_err());
    }

    #[test]
    fn one_that_is_sent_back_goes_on_from_the_round_before_and_after_the_end_from_what_is_there() {
        let mut job = job(Some(50.));
        gave(&mut job, &[100.]);
        round(&mut job, &[40.]);
        right(&mut job);
        taken_in(&mut job);
        let mut ended = job.clone();
        job.send_back(2, "It looks other than before.", "now").unwrap();
        assert_eq!((rounds(&job).best(), job.next()), (0, Some(Next::Do(2))));
        round(&mut job, &[45.]);
        right(&mut job);
        assert_eq!(job.next(), Some(Next::TakeIn(2)));

        ended.end("done").unwrap();
        let store = store();
        let mut anew = super::super::send_back(&store, &ended, 2, "It looks other than before.", "now").unwrap();
        assert_eq!(anew.next(), Some(Next::Measure(1)));
        anew.measured(1, Ok(vec![40.]), "now", 2).unwrap();
        // The number is reached already, and that is not what they said.
        assert_eq!(anew.next(), Some(Next::Do(1)));
        assert!(!rounds_of(&anew).files.is_empty() && rounds_of(&anew).each.len() == 1);
        change(&store, &anew.name, |job| job.measured(1, Ok(vec![40.]), "now", 2)).unwrap();
    }

    fn rounds_of(job: &Job) -> &Rounds {
        job.items[0].rounds.as_ref().unwrap()
    }

    #[test]
    fn what_the_person_leaves_as_it_is_ends_with_the_best() {
        let mut job = job(Some(10.));
        gave(&mut job, &[100.]);
        round(&mut job, &[40.]);
        job.round_is_there(2, 2, 3).unwrap();
        job.begin(2).unwrap();
        job.gave_up(2, "builder", "no model answers").unwrap();
        assert_eq!(job.next(), None, "it waits for them");
        job.left_with_the_best(2).unwrap();
        assert_eq!((job.next(), rounds(&job).best()), (Some(Next::Try(2)), 1));
    }

    #[test]
    fn a_number_is_shown_as_it_is_read() {
        assert_eq!([1480., 690.4, 12.34, 0.041_66, 0., -3.5, 100_000.].map(shown), ["1480", "690", "12.3", "0.0417", "0", "-3.5", "100000"]);
    }
}
