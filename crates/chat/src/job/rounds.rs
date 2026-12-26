//! rounds.rs: an item whose number was to get better, round by round, each measured.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Item, State};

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
    /// The person said more since the best was kept: it is tried with that before the next round.
    #[serde(default)]
    pub is_doubted: bool,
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
    /// What each run of the measure gave; none: it could not be measured, so it has no number. Of the first: nothing was
    /// there yet.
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
    pub(crate) fn number(&self) -> Option<f64> {
        sorted(&self.runs).get(self.runs.len() / 2).copied()
    }
}

fn sorted(runs: &[f64]) -> Vec<f64> {
    let mut runs = runs.to_vec();
    runs.sort_by(f64::total_cmp);
    runs
}

/// A number as a person reads it: `1480`, `12.3`, `0.0417`.
pub(crate) fn shown(number: f64) -> String {
    let places = if number == 0. { 0 } else { (2 - number.abs().log10().floor() as i32).clamp(0, 9) as usize };
    let words = format!("{number:.places$}");
    if words.contains('.') { words.trim_end_matches('0').trim_end_matches('.').to_string() } else { words }
}

impl Rounds {
    /// The last one that was kept and not found wrong.
    pub(crate) fn best(&self) -> usize {
        self.each.iter().rposition(|round| round.came == Came::Kept).unwrap_or(0)
    }

    pub(crate) fn number_of(&self, round: usize) -> Option<f64> {
        self.each.get(round)?.number()
    }

    pub(crate) fn is_reached(&self) -> bool {
        self.number_of(self.best()).zip(self.wanted).is_some_and(|(number, wanted)| if self.is_more_better { number >= wanted } else { number <= wanted })
    }

    /// A line for each round: its number, and what became of it.
    pub(crate) fn told(&self) -> Vec<String> {
        let line = |(at, round): (usize, &Round)| {
            let number = round.number().map_or("no number".to_string(), shown);
            let came = match &round.came {
                _ if at == 0 && round.runs.is_empty() => return "Before: nothing was there to be measured".to_string(),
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
    pub(crate) fn summed_up(&self) -> String {
        let best = self.best();
        let number = |round: usize| self.number_of(round).map_or("no number".to_string(), shown);
        let wanted = self.wanted.map_or(String::new(), |wanted| format!("; {} was wanted, and {}", shown(wanted), if self.is_reached() { "it is reached" } else { "it was not reached" }));
        let first = match best {
            0 => format!("it is as it was, {}", number(0)),
            best if self.number_of(0).is_none() => format!("round {best} is the best, {} where nothing was", number(best)),
            best => format!("round {best} is the best, {} where it was {}", number(best), number(0)),
        };
        format!("{}: {first}{wanted}. {} rounds were made.", self.number, self.each.len().saturating_sub(1))
    }
}

impl Item {
    /// What the main folder is to have of it now, where that is another round than it has, or was begun to be taken in.
    pub(crate) fn to_take_in(&self) -> Option<usize> {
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

    /// What is done of it is where the others find it.
    pub(super) fn is_in_main(&self) -> bool {
        self.to_take_in().is_none()
    }
}
