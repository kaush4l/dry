//! rounds.rs: what the code does itself for an item that goes round by round: the copies, running the measure, and
//! taking the best into the main folder. What comes of it is decided in `job/rounds.rs`.
//!
//! ```text
//!   quests/shop                      the main folder: no round is made in it
//!   quests/shop.copies/shop-1.2/0    how it was before
//!                               /1   each round, a copy of the best one then; one that is not kept is removed
//!                               /run what the measure is run in: the round once more, with the measure as it is kept
//!                               /try what the best is tried in, so that nothing a tester does is in it
//! ```
//!
//! Each step is done from the record and written down once it is whole, so one that was broken off, by a stop or
//! because the app was closed, is done again from its beginning. No model is asked here, and the person only whether the
//! measure may be run, where they are asked before a command.

use std::collections::{BTreeMap, BTreeSet};

use engine::Error;

use super::moment::{Does as Doing, Works};
use super::parts::OWN;
use super::work::Hands;
use super::{now, quest, shape};
use crate::desk::{GIT, Work, copy_of};
use crate::folder::{Home, Look};
use crate::job::rounds::{MEASURE, MEASURE_IN, Taking, shown};
use crate::job::{self, Job};
use crate::roles::worker;

/// What a comparison found.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Differs {
    /// Changed in the copy alone, or in both and the same.
    pub own: Vec<String>,
    /// Changed in the copy and, otherwise, in the main folder.
    pub both: Vec<String>,
    /// Left out, and new or other in the copy.
    pub left: Vec<String>,
    /// The main folder is not as it was when the copy was made.
    pub is_beside: bool,
}

impl Differs {
    fn add(&mut self, how: &str, file: String) {
        self.is_beside |= matches!(how, "main" | "both" | "there");
        match how {
            "own" | "there" => self.own.push(file),
            "both" => self.both.push(file),
            "left" => self.left.push(file),
            _ => {}
        }
    }
}

/// The most files a measure has.
const MOST_FILES: usize = 60;
/// What a machine writes there by itself: nobody made it, and nobody misses it.
pub(super) const NOT_ITS_OWN: [&str; 3] = ["__pycache__", ".pytest_cache", ".DS_Store"];

/// The folders of one item: the main one, and its copies beside it.
pub(super) struct Folders {
    hands: Hands,
    main: Home,
    quest: String,
    /// The copies are in here: `shop-1.2`.
    of: String,
}

impl Hands {
    pub(super) fn folders(&self, job: &Job, n: usize) -> Result<Folders, Error> {
        // The place is that of who makes it.
        let mut spec = worker(&self.files, &format!("{}.{n}", job.name), job.role_beneath(&job.items[n - 1].role), &[])?;
        spec.folder = Some(quest(&self.files, &job.quest)?.folder());
        Ok(Folders { hands: self.clone(), main: Home::of(&self.desk, &spec), quest: job.quest.clone(), of: format!("{}.{n}", job.name) })
    }

    /// The copy the next round is made in, made when it is not there: its folder.
    pub(super) async fn round_in(&self, job: &Job, n: usize) -> Result<String, Error> {
        let folders = self.folders(job, n)?;
        let rounds = job.items[n - 1].rounds.as_ref().expect("it goes round by round");
        let round = rounds.each.len().to_string();
        if !rounds.is_there {
            folders.copy(Some(&rounds.best().to_string()), &round).await?;
            let by = shape::rounds(&self.files);
            job::change(&self.files, &job.name, |job| job.round_is_there(n, by.least_gain, by.again))?;
        }
        Ok(folders.name(&round))
    }

    /// A copy of the best, or of what was made in one, for who tries it: its folder.
    pub(super) async fn try_in(&self, job: &Job, n: usize) -> Result<String, Error> {
        let folders = self.folders(job, n)?;
        let Some(rounds) = &job.items[n - 1].rounds else {
            folders.copy(Some(OWN), TRY).await?;
            return Ok(folders.name(TRY));
        };
        let best = rounds.best();
        // (What the main folder has may have been worked on since, by what builds on it.)
        folders.copy((rounds.main != best).then(|| best.to_string()).as_deref(), TRY).await?;
        Ok(folders.name(TRY))
    }

    /// Nobody tries it now.
    pub(super) async fn is_tried(&self, job: &Job, n: usize) -> Result<(), Error> {
        self.folders(job, n)?.remove(TRY).await
    }

    /// Measures what was made, or how it is before anything is, and judges it.
    pub(super) async fn measure(&self, job: &Job, n: usize) -> Result<(), Error> {
        let folders = self.folders(job, n)?;
        let rounds = job.items[n - 1].rounds.clone().expect("it goes round by round");
        let by = shape::rounds(&self.files);
        let round = rounds.each.len();
        let (mut files, copy) = (rounds.files.clone(), round.to_string());
        let mut came = Ok(Vec::new());
        let works = self.moments.of(&job.quest, &folders.of, &folders.of);
        works.does(Doing::Runs(MEASURE.to_string()));
        if round == 0 {
            folders.copy(None, &copy).await?;
        }
        if files.is_empty() {
            match folders.measure(&copy).await? {
                Ok(found) => files = found,
                Err(why) => came = Err(why),
            }
            if came.is_ok() {
                job::change(&self.files, &job.name, |job| job.measure_is(n, files.clone()))?;
            }
        } else if folders.texts(&copy, files.keys().cloned().collect()).await? != files {
            came = Err("it changed the measure, which is not what is to get better".to_string());
        }
        if came.is_ok() {
            came = folders.numbers(&copy, &files, by.runs, &works).await?;
            folders.remove(RUN).await?;
        }
        let most = self.watching().back;
        let job = job::change(&self.files, &job.name, |job| job.measured(n, came, &now(), most))?;
        folders.remove_if_not_kept(&job, n, round).await
    }

    /// Takes the best into the main folder, which has what is there in the others' stead from then on.
    pub(super) async fn take_in(&self, job: &Job, n: usize) -> Result<(), Error> {
        let folders = self.folders(job, n)?;
        let rounds = job.items[n - 1].rounds.as_ref().expect("it goes round by round");
        let Some(round) = job.items[n - 1].to_take_in() else { return Ok(()) };
        let (from, to) = (rounds.main.to_string(), round.to_string());
        let left = vec!["__pycache__".to_string()];
        folders.wake(&to).await?;
        if rounds.taking.is_none() {
            let found = folders.compared(&from, &to, left.clone()).await?;
            let is_committed = found.left.iter().any(|file| file.split('/').any(|name| name == GIT));
            let job = job::change(&self.files, &job.name, |job| job.takes_in(n, Taking { round, is_beside: found.is_beside, is_committed }))?;
            if job.items[n - 1].rounds.as_ref().is_none_or(|rounds| rounds.taking.is_none()) {
                return Ok(());
            }
        }
        let beside = folders.take_in(&from, &to, left).await?;
        job::change(&self.files, &job.name, |job| job.is_taken_in(n, beside.clone())).map(|_| ())
    }
}

const RUN: &str = "run";
pub(super) const TRY: &str = "try";

impl Folders {
    /// The name of one of its copies, from beside the main folder; of an empty one, of all of them.
    pub(super) fn name(&self, copy: &str) -> String {
        if copy.is_empty() { self.of.clone() } else { format!("{}/{copy}", self.of) }
    }

    pub(super) fn main_folder(&self) -> String {
        self.main.folder()
    }

    /// The machine they are all in.
    pub(super) fn machine(&self) -> &'static str {
        self.main.machine().name()
    }

    /// What was changed from one copy to another is in the main folder from then on. Where what others had changed there
    /// meanwhile is kept, in words for the person; none where nothing was in the way.
    pub(super) async fn take_in(&self, from: &str, to: &str, left: Vec<String>) -> Result<Option<String>, Error> {
        let beside = format!("{}-yours", self.of);
        let work = Work::TakeIn { folder: self.main.folder(), from: self.name(from), to: self.name(to), beside: beside.clone(), into: None, left };
        // (A stop does not let go of this: of what was found right all is in the folder, or nothing.)
        let said = self.main.ask(work).await.map_err(Error::Machine)?.words;
        let others: Vec<&str> = lines(&said).map(|file| file.trim_start_matches("./")).collect();
        let where_ = copy_of(&quest(&self.hands.files, &self.quest)?.folder(), &beside);
        Ok((!others.is_empty()).then(|| format!("Changed by another while this was made: {}. That is not in the folder now: it is kept in {where_}", others.join(", "))))
    }

    /// What was changed from one copy to another, and in the main folder. (A machine says only so much at once.)
    pub(super) async fn compared(&self, from: &str, to: &str, left: Vec<String>) -> Result<Differs, Error> {
        let (mut found, mut after) = (Differs::default(), 0);
        loop {
            let said = self.asked(Work::Compare { folder: self.main.folder(), from: self.name(from), to: self.name(to), left: left.clone(), after }).await?;
            let mut each = lines(&said).filter_map(|line| line.split_once(' '));
            let all = each.next().filter(|(how, _)| *how == "all").and_then(|(_, all)| all.parse::<usize>().ok());
            let before = after;
            for (how, file) in each {
                found.add(how, file.trim_start_matches("./").to_string());
                after += 1;
            }
            match all {
                Some(all) if after >= all => return Ok(found),
                Some(_) if after > before => {}
                _ => return Err(Error::Machine(format!("what was changed in {} could not be read: {said}", self.name(to)))),
            }
        }
    }

    pub(super) fn folder(&self, copy: &str) -> String {
        copy_of(&self.main.folder(), &self.name(copy))
    }

    /// What came of it. An error is that it was not done: no machine, no yes, or the person stopped it. Nothing is
    /// written down then, and the work rests with that reason.
    pub(super) async fn asked(&self, work: Work) -> Result<String, Error> {
        match self.hands.stop.or_stopped(self.main.ask(work)).await {
            None => Err(Error::ByPerson),
            Some(came) => came.map(|said| said.words).map_err(Error::Machine),
        }
    }

    /// Files that wait for the machine are written there.
    pub(super) async fn wake(&self, copy: &str) -> Result<(), Error> {
        self.asked(Work::Wake { folder: self.folder(copy) }).await.map(|_| ())
    }

    pub(super) async fn copy(&self, from: Option<&str>, to: &str) -> Result<(), Error> {
        self.quiet(to).await?;
        if let Some(from) = from {
            self.wake(from).await?;
        }
        let work = Work::Copy { folder: self.main.folder(), from: from.map(|from| self.name(from)), to: self.name(to) };
        self.asked(work).await.map(|_| ())
    }

    pub(super) async fn remove(&self, copy: &str) -> Result<(), Error> {
        for copy in if copy.is_empty() { &[RUN, TRY, OWN][..] } else { std::slice::from_ref(&copy) } {
            self.quiet(copy).await?;
        }
        self.asked(Work::Remove { folder: self.main.folder(), copy: self.name(copy) }).await.map(|_| ())
    }

    async fn remove_if_not_kept(&self, job: &Job, n: usize, round: usize) -> Result<(), Error> {
        let is_kept = job.items[n - 1].rounds.as_ref().is_none_or(|rounds| rounds.each.get(round).is_none_or(|round| round.came == job::rounds::Came::Kept));
        if is_kept { Ok(()) } else { self.remove(&round.to_string()).await }
    }

    /// Nothing that was started in a copy goes on: it would hold its files, and take time from what is measured.
    pub(super) async fn quiet(&self, copy: &str) -> Result<(), Error> {
        let folder = self.folder(copy);
        let said = self.asked(Work::Runs { folder: folder.clone() }).await?;
        let runs = serde_json::from_str::<serde_json::Value>(&said).unwrap_or_default();
        let is_over = |run: &&serde_json::Value| run["state"] == "ended";
        for name in runs["runs"].as_array().into_iter().flatten().filter(|run| !is_over(run)).filter_map(|run| run["name"].as_str()) {
            // (It may have ended by itself since.)
            match self.asked(Work::Stop { folder: folder.clone(), name: name.to_string() }).await {
                Err(Error::ByPerson) => return Err(Error::ByPerson),
                _ => {}
            }
        }
        Ok(())
    }

    async fn look(&self, copy: &str, expanded: Vec<String>, open: Vec<String>) -> Result<Look, Error> {
        let said = self.asked(Work::Look { folder: self.folder(copy), expanded, open, needs: Some(String::new()) }).await?;
        serde_json::from_str(&said).map_err(|problem| Error::Machine(format!("what the machine said of the folder could not be read: {problem}")))
    }

    /// The measure's files as they are in this copy, or why they are no measure.
    async fn measure(&self, copy: &str) -> Result<Result<BTreeMap<String, String>, String>, Error> {
        let mut folders = BTreeSet::from([MEASURE_IN.to_string()]);
        let paths: BTreeSet<String> = loop {
            let look = self.look(copy, folders.iter().cloned().collect(), Vec::new()).await?;
            let is_its = |path: &str| path.starts_with(&format!("{MEASURE_IN}/")) && !path.split('/').any(|name| NOT_ITS_OWN.contains(&name));
            let (more, files): (Vec<_>, Vec<_>) = look.tree.into_iter().filter(|seen| is_its(&seen.path)).partition(|seen| seen.dir);
            let before = folders.len();
            folders.extend(more.into_iter().map(|seen| seen.path));
            if folders.len() == before {
                break files.into_iter().map(|seen| seen.path).collect();
            }
        };
        let run = MEASURE.rsplit(' ').next().unwrap_or_default();
        if !paths.contains(run) {
            return Ok(Err(format!("There is no {run}.")));
        }
        if paths.len() > MOST_FILES {
            return Ok(Err(format!("{MEASURE_IN}/ has {} files, and {MOST_FILES} at the most can be kept: let {run} make the others when it runs.", paths.len())));
        }
        let files = self.texts(copy, paths.clone()).await?;
        Ok(match paths.into_iter().find(|path| !files.contains_key(path)) {
            Some(path) => Err(format!("{path} is no text file, or too long to be kept: let {run} make it when it runs.")),
            None => Ok(files),
        })
    }

    /// Those of these files that are whole texts.
    pub(super) async fn texts(&self, copy: &str, paths: BTreeSet<String>) -> Result<BTreeMap<String, String>, Error> {
        let look = self.look(copy, Vec::new(), paths.into_iter().collect()).await?;
        Ok(look.files.into_iter().filter(|file| file.problem.is_none() && !file.cut).map(|file| (file.path, file.text)).collect())
    }

    /// The number of each run, or why there is none. Each has the measure as it is kept, whatever a round or the run
    /// before made of it.
    async fn numbers(&self, copy: &str, files: &BTreeMap<String, String>, runs: usize, works: &Works) -> Result<Result<Vec<f64>, String>, Error> {
        self.quiet(copy).await?;
        self.copy(Some(copy), RUN).await?;
        let mut numbers = Vec::new();
        for run in 1..=runs {
            for (path, text) in files {
                self.asked(Work::Write { folder: self.folder(RUN), path: path.clone(), text: text.clone() }).await?;
            }
            let so_far = numbers.last().map(|number| format!(" → {}", shown(*number))).unwrap_or_default();
            works.does(Doing::Runs(format!("{MEASURE}, {run} / {runs}{so_far}")));
            let command = Work::Run { folder: self.folder(RUN), command: MEASURE.to_string(), by: self.of.clone() };
            let said = match self.asked(command).await {
                Ok(said) => said,
                // It ran, and said by itself that something is wrong, or took too long.
                Err(Error::Machine(said)) if ["[exit ", "[stopped"].iter().any(|end| said.lines().last().is_some_and(|line| line.contains(end) && line.ends_with(']'))) => {
                    return Ok(Err(format!("The measure ended with an error: {}", last(&said))));
                }
                Err(why) => return Err(why),
            };
            match number_in(&said) {
                Some(number) => numbers.push(number),
                None => return Ok(Err(format!("The last line of the measure is no number: {}", last(&said)))),
            }
        }
        Ok(Ok(numbers))
    }
}

/// The lines a command wrote, without what stands before and after them.
pub(super) fn lines(said: &str) -> impl Iterator<Item = &str> {
    let said = said.rsplit_once("[exit ").map_or(said, |(said, _)| said);
    let said = said.split_once(": ").map_or(said, |(_, said)| said);
    said.lines().map(str::trim).filter(|line| !line.is_empty())
}

/// The number the last line is; a word for what it counts may stand after it.
fn number_in(said: &str) -> Option<f64> {
    let mut words = lines(said).last()?.split_whitespace();
    let number = words.next()?.parse().ok().filter(|number: &f64| number.is_finite())?;
    (words.count() <= 1).then_some(number)
}

/// The end of what it wrote, for who mends it.
fn last(said: &str) -> String {
    let said = said.trim();
    let from = said.char_indices().rev().nth(599).map_or(0, |(at, _)| at);
    said[from..].to_string()
}

#[cfg(test)]
mod tests;
