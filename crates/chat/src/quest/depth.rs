//! depth.rs: what came of a quest, in three depths over one record.
//!
//! ```text
//!   what the model wrote ─► claims ─► names an item that is there?  ──no──► taken out
//!                                     its numbers are in that item?  ──no──► taken out
//!                                            │ yes
//!                                            ▼
//!      in a nutshell   what needs you and what is not done first (code), then the claims: two sentences
//!      a dive          made, proved, chosen, open; and under it the numbers (code)
//!      a deep dive     each item with all that is kept of it (code): no model, so nothing is made up
//! ```
//!
//! What this cannot see: a claim that names the right item and says something of it that is not so, in
//! words and not in numbers. That is why each claim keeps the name of its item: it opens the deep dive.

use std::collections::BTreeSet;
use std::sync::Arc;

use engine::message::seconds_between;
use engine::{Called, Error, Store};
use serde::{Deserialize, Serialize};

use super::watch::{self, short};
use super::{Quest, Turn, name_of};
use crate::job::rounds::shown;
use crate::job::{ITSELF, Item, Job, State, sentences};

/// The sections the model writes, in the order they are read.
const SECTIONS: [&str; 5] = ["nutshell", "made", "proved", "chosen", "open"];
/// The most sentences: of the nutshell, and of each section of the dive, so that it is half a page.
const NUTSHELL: usize = 2;
const DIVE: usize = 4;

/// What came of a quest, as it was told. Each sentence ends with the item it rests on: `[1.2]`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    pub nutshell: String,
    /// The whole answer, where what was wanted is one.
    #[serde(default)]
    pub answer: String,
    #[serde(default)]
    pub made: String,
    #[serde(default)]
    pub proved: String,
    #[serde(default)]
    pub chosen: String,
    #[serde(default)]
    pub open: String,
    /// What the model wrote and was taken out, each with the reason.
    #[serde(default)]
    pub taken_out: Vec<String>,
}

/// The first sentences of an answer that say something: no title, no list, and nothing that only leads to one.
fn gist(answer: &str) -> String {
    let is_said = |line: &&str| !line.trim().is_empty() && !line.trim_end().ends_with(':') && !line.trim_start().starts_with(['-', '*', '#', '|', '`']);
    let said: Vec<String> = answer.lines().filter(is_said).flat_map(sentences).take(NUTSHELL).collect();
    if said.is_empty() { "The answer is a list.".to_string() } else { said.join(" ") }
}

/// One part of a dive or a deep dive.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub about: About,
    /// The item, as a claim names it, and what it is: only of one.
    pub item: Option<(String, String)>,
    pub words: String,
}

/// What a part tells. A page says it in the person's own language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Nutshell,
    Answer,
    Made,
    Proved,
    Chosen,
    Open,
    /// The numbers, counted by code.
    Counted,
}

impl About {
    fn title(self) -> &'static str {
        match self {
            About::Made => "What was made",
            About::Proved => "How it was proved",
            About::Chosen => "What was chosen for you",
            About::Open => "What is open",
            About::Nutshell | About::Answer | About::Counted => "",
        }
    }
}

fn part(about: About, words: impl Into<String>) -> Part {
    Part { about, item: None, words: words.into() }
}

/// The folder in an item's copy that it was made in.
const OWN: &str = "own";
/// The most letters of what one line has of a result.
const LONG: usize = 300;

/// A quest with its jobs, and what was called in each turn.
#[derive(Clone, PartialEq)]
pub struct Record {
    pub quest: Quest,
    pub jobs: Vec<Job>,
    calls: Vec<Vec<Called>>,
}

/// Counted by code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Numbers {
    pub items: usize,
    pub done: usize,
    pub not_tried: usize,
    pub stuck: usize,
    pub open: usize,
    pub calls: u32,
    pub sent: u64,
    pub seconds: u32,
}

impl Record {
    pub fn read(store: &Arc<dyn Store>, name: &str) -> Result<Record, Error> {
        let quest = super::quest(store, name)?;
        let calls = quest.turns.iter().map(|turn| Ok(watch::calls(&store.messages(&turn.chat)?))).collect::<Result<_, Error>>()?;
        Ok(Record { jobs: super::jobs(store, name)?, quest, calls })
    }

    fn every(&self) -> impl Iterator<Item = (&Job, usize, &Item)> {
        self.jobs.iter().flat_map(|job| job.numbered().map(move |(n, item)| (job, n, item)))
    }

    /// The items as they stand. One that was sent back after its end is the one it became, in the later job.
    pub(crate) fn items(&self) -> impl Iterator<Item = (&Job, usize, &Item)> {
        let became: BTreeSet<&String> = self.every().filter_map(|(.., item)| item.again.as_ref()).collect();
        self.every().filter(move |(job, n, _)| !became.contains(&name_of(&job.name, *n)))
    }

    /// All that the person said, in the order they did: what they wanted first, and what came after.
    pub(crate) fn said(&self) -> String {
        let since = self.jobs.iter().flat_map(|job| &job.said).filter(|sentence| sentence.at.is_some());
        let mut since: Vec<(&str, &str)> = since.map(|sentence| (sentence.at.as_deref().unwrap_or_default(), sentence.words.as_str())).chain(self.quest.later.iter().map(|later| (later.at.as_str(), later.words.as_str()))).collect();
        since.sort_by_key(|(at, _)| *at);
        // (A job that begins with what was sent back has the sentences of the one before.)
        let mut said: Vec<&str> = vec![&self.quest.wants];
        for (_, words) in since {
            if !said.contains(&words) {
                said.push(words);
            }
        }
        said.join("\n")
    }

    fn item(&self, name: &str) -> Option<(&Job, usize, &Item)> {
        self.every().find(|(job, n, _)| name_of(&job.name, *n) == name)
    }

    pub(crate) fn numbers(&self) -> Numbers {
        let mut numbers = Numbers::default();
        for job in &self.jobs {
            let stuck = job.stuck();
            // One that was split is its parts.
            let is_there = |n: &usize| self.items().any(|(other, there, _)| (&other.name, there) == (&job.name, *n));
            // Nor is one of them what they want no more.
            for (n, item) in job.numbered().filter(|(n, item)| item.parts().is_empty() && !matches!(item.state, State::Left { .. }) && is_there(n)) {
                numbers.items += 1;
                match item.state {
                    State::Done { .. } => numbers.done += 1,
                    State::NotTried { .. } => numbers.not_tried += 1,
                    _ if stuck.iter().any(|(held, _)| *held == n) => numbers.stuck += 1,
                    _ => numbers.open += 1,
                }
            }
        }
        let mut until = "";
        for turn in &self.quest.turns {
            numbers.calls += turn.calls;
            numbers.sent += turn.sent;
            // (What two did at once counts once: it is how long the person waited.)
            numbers.seconds += turn.seconds.saturating_sub(seconds_between(&turn.began, until).unwrap_or(0));
            until = turn.ended.as_deref().filter(|ended| until.is_empty() || seconds_between(until, ended).is_some()).unwrap_or(until);
        }
        numbers
    }

    fn stands(&self, job: &Job, n: usize) -> String {
        let rounds = job.items[n - 1].rounds.as_ref().filter(|rounds| !rounds.each.is_empty()).map(|rounds| format!(" ({})", rounds.summed_up().trim_end_matches('.')));
        format!("{}{}", self.is(job, n), rounds.unwrap_or_default())
    }

    fn is(&self, job: &Job, n: usize) -> String {
        match &job.items[n - 1].state {
            State::Done { by, saw, .. } => format!("done; seen by {by}: {}", short(saw, LONG)),
            State::NotTried { by, why } => format!("made, and not tried ({by}): {}", short(why, LONG)),
            State::Split { into, .. } => format!("split into {}", into.iter().map(|part| name_of(&job.name, *part)).collect::<Vec<_>>().join(", ")),
            State::Stuck { why } => format!("not done: {}", short(why, LONG)),
            State::Left { why } => format!("left out, as they wanted: {}", short(why, LONG)),
            _ => match job.stuck().into_iter().find(|(held, _)| *held == n) {
                Some((_, why)) => format!("not done: {why}"),
                None => "not done yet".to_string(),
            },
        }
    }

    /// What is not done, was not tried, or was not seen, each as a sentence.
    fn unfinished(&self) -> Vec<String> {
        let is_whole = |(job, n, item): &(&Job, usize, &Item)| item.parts().is_empty() && !matches!(job.items[n - 1].state, State::Done { .. } | State::Left { .. });
        let not_held = self.jobs.iter().filter_map(|job| job.not_held.as_ref()).map(|why| format!("Nobody held it against all that you said: {}.", short(why, LONG).trim_end_matches('.')));
        let unseen = self.items().flat_map(|(job, n, item)| item.unseen.iter().map(move |unseen| ended(&format!("Not seen: {}", short(unseen, LONG)), &name_of(&job.name, n))));
        self.items().filter(is_whole).map(|(job, n, item)| ended(&format!("\"{}\" is {}", item.what, self.stands(job, n)), &name_of(&job.name, n))).chain(unseen).chain(self.apart()).chain(not_held).collect()
    }

    /// Where that is which was made in a copy and did not come into the folder.
    fn apart(&self) -> Vec<String> {
        let is_apart = |(job, n, item): &(&Job, usize, &Item)| matches!(item.state, State::Done { .. } | State::NotTried { .. } | State::Left { .. } | State::Stuck { .. }) && item.part.as_ref().is_some_and(|part| part.is_there) && !job.is_in_the_folder(*n);
        let is_in = |job: &Job, n: usize| crate::desk::copy_of(&self.quest.folder(), &format!("{}.{n}/{OWN}", job.name));
        self.items().filter(is_apart).map(|(job, n, item)| ended(&format!("What there is of \"{}\" is not in the folder: it is in {}", item.what, is_in(job, n)), &name_of(&job.name, n))).collect()
    }

    fn turns_on<'a>(&'a self, job: &'a Job, n: usize) -> impl Iterator<Item = (&'a Turn, &'a Vec<Called>)> {
        self.quest.turns.iter().zip(&self.calls).filter(move |(turn, _)| turn.job == job.name && turn.item == n)
    }

    /// The numbers an item may be told with: those in what was asked, said, shown and called. How long it
    /// took and how much was sent are not among them: those are the code's to say. Nor is a number that only
    /// who made it, or tried it, said: no call showed it.
    fn numbers_of(&self, name: &str) -> BTreeSet<String> {
        let Some((job, n, item)) = self.item(name) else { return BTreeSet::new() };
        let mut words = vec![item.what.clone(), item.done_when.clone(), self.said()];
        words.extend(item.told.iter().cloned());
        words.extend(item.rounds.iter().flat_map(|rounds| rounds.told().into_iter().chain([rounds.summed_up()])));
        match &item.state {
            State::Done { showed, .. } => words.extend(showed.iter().cloned()),
            State::NotTried { why, .. } | State::Stuck { why } => words.push(why.clone()),
            _ => {}
        }
        words.extend(self.turns_on(job, n).flat_map(|(_, calls)| calls.iter().map(Called::write)));
        words.iter().flat_map(|words| numbers(words)).collect()
    }

    /// What a claim rests on does not hold it, and why.
    fn refused(&self, claim: &str) -> Option<String> {
        let names = named(claim);
        if names.is_empty() {
            return Some("it names no item".to_string());
        }
        if let Some(unknown) = names.iter().find(|name| self.item(name).is_none()) {
            return Some(format!("there is no item {unknown}"));
        }
        self.made_up(&without_names(claim), &names)
    }

    /// The first number of these words that is not in the record of these items.
    fn made_up(&self, words: &str, names: &[String]) -> Option<String> {
        let known: BTreeSet<String> = names.iter().flat_map(|name| self.numbers_of(name)).collect();
        let made_up = numbers(words).into_iter().find(|number| !known.contains(number))?;
        Some(format!("{made_up} is not in the record of {}", names.join(", ")))
    }

    /// What one who worked on this item says of it, without the sentences whose numbers are made up. Those go
    /// to `taken_out`.
    fn own_words(&self, said: &str, name: &str, taken_out: &mut Vec<String>) -> String {
        let names = [name.to_string()];
        let line = |line: &str| {
            let (bad, fine): (Vec<_>, Vec<_>) = sentences(line).into_iter().map(|sentence| (self.made_up(without_mark(&sentence), &names), sentence)).partition(|(why, _)| why.is_some());
            if bad.is_empty() {
                return Some(line.to_string());
            }
            taken_out.extend(bad.into_iter().map(|(why, sentence)| format!("{} ({})", without_mark(&sentence), why.unwrap_or_default())));
            let fine: Vec<String> = fine.into_iter().map(|(_, sentence)| sentence).collect();
            (!fine.is_empty()).then(|| fine.join(" "))
        };
        said.trim().lines().filter_map(line).collect::<Vec<_>>().join("\n")
    }

    /// The claim, with what the code knows of its item where that is less than done.
    fn honest(&self, claim: String) -> String {
        let less = named(&claim).into_iter().find_map(|name| {
            let (job, n, item) = self.item(&name)?;
            match item.state {
                State::NotTried { .. } => Some(format!("(Nobody tried {name}.)")),
                State::Left { .. } => Some(format!("({name} was left out, as you wanted.)")),
                _ if !job.is_closed(n) => Some(format!("({name} is not done.)")),
                _ => None,
            }
        });
        less.map_or(claim.clone(), |less| format!("{claim} {less}"))
    }

    /// What the model wrote, without what rests on nothing, and with what the code has to say first.
    pub(crate) fn told(&self, written: &str) -> Told {
        let mut taken_out = Vec::new();
        let mut claims = |section: &str| -> Vec<String> {
            let (fine, bad): (Vec<_>, Vec<_>) = claims(&section_of(written, section)).into_iter().map(|claim| (self.refused(&claim), claim)).partition(|(why, _)| why.is_none());
            taken_out.extend(bad.into_iter().map(|(why, claim)| format!("{claim} ({})", why.unwrap_or_default())));
            fine.into_iter().map(|(_, claim)| self.honest(claim)).collect()
        };
        let [nutshell, made, proved, chosen, open] = SECTIONS.map(&mut claims);
        let first = self.first();
        let unfinished = self.unfinished();
        let mut whole: Vec<String> = first.into_iter().chain(nutshell).collect();
        // An answer needs no claim about it.
        let answer = self.answer();
        if !answer.is_empty() && self.numbers().done == self.numbers().items && self.items().all(|(.., item)| item.is_question) {
            whole = vec![gist(&answer)];
        }
        if whole.is_empty() {
            let line = self.in_a_line(&mut taken_out);
            whole.push(line);
        }
        if self.items().any(|(.., item)| !item.unseen.is_empty()) {
            whole.insert(1, "Something of it was not seen: it stands under what is open.".to_string());
        }
        // One item that nobody had to write about: who made it and who tried it say it themselves.
        let (mut made, mut proved) = (made, proved);
        if let (true, Some((job, n, Item { state: State::Done { by, saw, did, .. }, .. }))) = (written.is_empty() && self.numbers().items == 1, self.items().last()) {
            let name = name_of(&job.name, n);
            let mut own = |said: &str| Some(self.own_words(said, &name, &mut taken_out)).filter(|said| !said.is_empty()).map(|said| format!("{said} [{name}]"));
            made.extend(own(did));
            proved.extend(if by == ITSELF { None } else { own(saw) });
        }
        let cut = |claims: Vec<String>, most: usize| claims.into_iter().take(most).collect::<Vec<_>>().join(" ");
        // What is not done is never cut.
        let open = unfinished.into_iter().chain(open.into_iter().take(DIVE)).collect::<Vec<_>>().join(" ");
        Told { nutshell: cut(whole, NUTSHELL), answer, made: cut(made, DIVE), proved: cut(proved, DIVE), chosen: cut(chosen, DIVE), open, taken_out }
    }

    /// What was asked and is answered: by who looked for it, or by the super agent as it gave out the rest.
    fn answer(&self) -> String {
        let looked = self.items().filter(|(.., item)| item.is_question).filter_map(|(_, _, item)| if let State::Done { saw, .. } = &item.state { Some(saw.clone()) } else { None });
        let known = self.jobs.iter().flat_map(|job| &job.said).filter_map(|sentence| Some(format!("{} {}", sentence.words, sentence.answer.as_ref()?)));
        looked.chain(known).collect::<Vec<_>>().join("\n\n")
    }

    /// What stands before anything a model says: what needs the person, and what is not done.
    fn first(&self) -> Vec<String> {
        let needs = self.quest.questions.iter().find(|question| question.answered.is_none()).map(|question| format!("Needs you: {}{}", question.what, if question.what.ends_with(['?', '.', '!']) { "" } else { "." }));
        let numbers = self.numbers();
        let less = [(numbers.stuck, "stuck"), (numbers.open, "not done yet"), (numbers.not_tried, "made but not tried")];
        let less: Vec<String> = less.into_iter().filter(|(count, _)| *count > 0).map(|(count, what)| format!("{count} {what}")).collect();
        let less = (!less.is_empty()).then(|| format!("Of {} items: {}.", numbers.items, less.join(", ")));
        needs.into_iter().chain(less).chain(self.not_reached()).collect()
    }

    /// The numbers that were wanted and are not there, of what is done.
    fn not_reached(&self) -> Vec<String> {
        let line = |(job, n, item): (&Job, usize, &Item)| {
            let rounds = item.rounds.as_ref().filter(|rounds| job.is_closed(n) && !rounds.each.is_empty() && !rounds.is_reached())?;
            let (wanted, best) = (rounds.wanted?, rounds.number_of(rounds.best())?);
            Some(format!("The number you wanted was not reached: {}, and {} was wanted ({}) [{}].", shown(best), shown(wanted), rounds.number, name_of(&job.name, n)))
        };
        self.items().filter_map(line).collect()
    }

    /// Without a model: of one item, what was seen; of more, how many.
    fn in_a_line(&self, taken_out: &mut Vec<String>) -> String {
        if self.items().next().is_none() {
            return "Nothing is made yet.".to_string();
        }
        let mut done = self.items().filter_map(|(job, n, item)| match &item.state {
            State::Done { by, saw, .. } if by == ITSELF => {
                let name = name_of(&job.name, n);
                let said = self.own_words(saw, &name, taken_out);
                Some(ended(&if said.is_empty() { format!("Done, as its own tool showed: {}", item.what) } else { gist(&said) }, &name))
            }
            State::Done { by, .. } => {
                let done = ended(&format!("Done, and tried by the {by}: {}", item.what), &name_of(&job.name, n));
                // (What it is was written before that.)
                let since = job.said_since(n).join(" ");
                Some(if since.is_empty() { done } else { format!("{done} You said since: “{}”", short(&since, LONG)) })
            }
            _ => None,
        });
        match (done.next(), self.numbers()) {
            (Some(only), Numbers { items: 1, .. }) => only,
            (_, Numbers { items: 0, .. }) => "All of it was left out, as you wanted.".to_string(),
            (_, numbers) => format!("{} of {} items are done, and each was seen to be right.", numbers.done, numbers.items),
        }
    }

    /// The numbers as a line, under every dive.
    pub(crate) fn counted(&self) -> String {
        if self.jobs.is_empty() {
            let numbers = self.numbers();
            return format!("Nothing was made or changed for this. Answers asked of models: {}; letters sent: {}; time: {} s.", numbers.calls, numbers.sent, numbers.seconds);
        }
        let Numbers { items, done, not_tried, stuck, open, calls, sent, seconds } = self.numbers();
        format!("Items: {items}; done {done}, not tried {not_tried}, stuck {stuck}, open {open}. Answers asked of models: {calls}; letters sent: {sent}; time: {} min {} s.", seconds / 60, seconds % 60)
    }

    fn so_far(&self) -> Told {
        self.quest.told.clone().unwrap_or_else(|| self.told(""))
    }

    /// Half a page: what was told, and under it the numbers.
    pub fn dive(&self) -> Vec<Part> {
        let told = self.so_far();
        // (A short answer is its own nutshell.)
        let answer = Some(told.answer).filter(|answer| !told.nutshell.contains(answer.as_str())).unwrap_or_default();
        let parts = [(About::Nutshell, told.nutshell), (About::Answer, answer), (About::Made, told.made), (About::Proved, told.proved), (About::Chosen, told.chosen), (About::Open, told.open), (About::Counted, self.counted())];
        parts.into_iter().filter(|(_, words)| !words.is_empty()).map(|(about, words)| part(about, words)).collect()
    }
}

/// These parts as Markdown.
pub fn markdown(parts: &[Part]) -> String {
    let one = |part: &Part| match (&part.item, part.about.title()) {
        (Some((name, what)), _) => format!("### [{name}] {what}\n{}", part.words),
        (None, "") => part.words.clone(),
        (None, title) => format!("## {title}\n{}", part.words),
    };
    parts.iter().map(one).collect::<Vec<_>>().join("\n\n")
}

/// A sentence with the item it rests on at its end.
fn ended(sentence: &str, item: &str) -> String {
    format!("{} [{item}].", sentence.trim_end_matches(['.', ' ']))
}

/// What stands after `name:` up to the next section.
fn section_of(written: &str, name: &str) -> String {
    let title = |line: &str| {
        let (title, rest) = line.trim_start_matches(['#', '*', '-', ' ']).split_once(':')?;
        let title = title.trim_matches(['*', ' ']).to_lowercase();
        SECTIONS.iter().find(|section| **section == title).map(|section| (*section, rest.trim_start_matches('*').to_string()))
    };
    let (mut now, mut found) = ("", Vec::new());
    for line in written.lines() {
        let words = match title(line) {
            Some((section, rest)) => {
                now = section;
                rest
            }
            None => line.to_string(),
        };
        if now == name {
            found.push(words);
        }
    }
    found.join("\n")
}

/// The sentences, each with the items it names, also where a model put those after the full stop.
fn claims(text: &str) -> Vec<String> {
    let mut claims: Vec<String> = Vec::new();
    for sentence in sentences(text) {
        let mut rest = sentence.trim_start_matches(['-', '*', ' ']).to_string();
        while let Some((name, after)) = rest.strip_prefix('[').and_then(|rest| rest.split_once(']')).filter(|_| !claims.is_empty()).map(|(name, after)| (name.to_string(), after.trim_start_matches(['.', ' ']).to_string())) {
            let last = claims.last_mut().expect("there is one");
            *last = format!("{} [{name}].", last.trim_end_matches('.'));
            rest = after;
        }
        if rest.chars().any(char::is_alphanumeric) {
            claims.push(rest);
        }
    }
    claims
}

/// The items a sentence names: `[1.2]`, `[1.2, 1.3]`.
fn named(claim: &str) -> Vec<String> {
    let inside = claim.split('[').skip(1).filter_map(|rest| rest.split_once(']')).flat_map(|(names, _)| names.split(','));
    inside.map(|name| name.trim().to_string()).filter(|name| name.contains('.') && name.chars().all(|letter| letter.is_ascii_digit() || letter == '.')).collect()
}

/// A line of a list without its mark: `1. It runs` has no 1 in it.
fn without_mark(line: &str) -> &str {
    let line = line.trim_start_matches(['-', '*', ' ']);
    line.split_once(". ").filter(|(number, _)| !number.is_empty() && number.chars().all(|letter| letter.is_ascii_digit())).map_or(line, |(_, rest)| rest)
}

fn without_names(claim: &str) -> String {
    let mut parts = claim.split('[');
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |text, part| text + " " + part.split_once(']').map_or(part, |(_, after)| after))
}

/// Every number in these words: `3`, `0.5`, `1,200` as `1200`.
fn numbers(words: &str) -> BTreeSet<String> {
    let of = |run: &str| run.trim_matches(['.', ',']).replace(',', "");
    words.split(|letter: char| !letter.is_ascii_digit() && letter != '.' && letter != ',').map(of).filter(|number| !number.is_empty()).collect()
}

#[cfg(test)]
pub(super) mod tests {
    use serde_json::{Value, json};

    use engine::{Message, Role};

    use super::*;
    use crate::tests::store;
    use crate::values;

    /// A quest and its one job, as the app before missions wrote them; one worked on the first item.
    pub fn kept(store: &Arc<dyn Store>, name: &str, wants: &str, items: &[Value]) {
        let job = format!("{name}-1");
        let said: Vec<Value> = sentences(wants).into_iter().map(|words| json!({ "words": words })).collect();
        let turn = json!({ "job": job, "item": 1, "is_trying": false, "role": "builder", "model": "local", "why": "the app's one model", "chat": format!("{job}.1.1"), "began": "2026-12-24T05:10:00-05:00", "ended": "2026-12-24T05:15:00-05:00", "came": "handed in", "calls": 7, "sent": 9000, "seconds": 95 });
        let quest = json!({ "wants": wants, "began": "2026-12-24T05:10:00-05:00", "turns": [turn] });
        store.write(super::super::KIND, name, &values(&[("record", &quest.to_string())])).unwrap();
        store.write(crate::job::KIND, &job, &values(&[("quest", name), ("list", &json!({ "said": said, "items": items }).to_string())])).unwrap();
    }

    fn item(what: &str, from: usize, state: Value) -> Value {
        json!({ "what": what, "from": [from], "role": "builder", "needs": [], "done_when": "it is there", "state": state })
    }

    /// Of three items one is done, one is made and not tried, one is stuck.
    fn three() -> Record {
        let store = store();
        let done = json!({ "done": { "by": "tester", "saw": "12 tests ran", "showed": ["terminal.run(python3 -m unittest) → Ran 12 tests"], "did": "wrote it" } });
        kept(&store, "tracker", "Make me a tracker. Make it blue. Tell Bo.", &[item("The tracker", 1, done), item("Blue", 2, json!({ "not_tried": { "by": "tester", "why": "no screen here" } })), item("Bo knows", 3, json!({ "stuck": { "why": "no address of Bo" } }))]);
        store.append("tracker-1.1.1", &[Message::now(Role::Tool, Called::new("files.write", "a.py, x", Ok("wrote a.py".into())).write())]).unwrap();
        Record::read(&store, "tracker").unwrap()
    }

    #[test]
    fn one_that_was_kept_opens_with_what_is_not_done_first_and_the_codes_numbers_last() {
        let record = three();
        assert_eq!(record.numbers(), Numbers { items: 3, done: 1, not_tried: 1, stuck: 1, open: 0, calls: 7, sent: 9000, seconds: 95 });
        let dive = markdown(&record.dive());
        assert!(dive.starts_with("Of 3 items: 1 stuck, 1 made but not tried."), "{dive}");
        assert!(dive.contains("\"Blue\" is made, and not tried (tester): no screen here [1.2]. \"Bo knows\" is not done: no address of Bo [1.3]."), "{dive}");
        assert!(dive.ends_with("Items: 3; done 1, not tried 1, stuck 1, open 0. Answers asked of models: 7; letters sent: 9000; time: 1 min 35 s."), "{dive}");
    }

    #[test]
    fn a_number_that_only_who_worked_said_is_taken_out() {
        let store = store();
        kept(&store, "dark", "Make the app dark.", &[item("Dark", 1, json!({ "done": { "by": "tester", "saw": "Night 2 is there. I looked 9 times.", "showed": ["terminal.run(ls) → Night 2"], "did": "I made it dark.\n- 5 colours were changed.\n- Night 2 is set." } }))]);
        let told = Record::read(&store, "dark").unwrap().told("");
        assert_eq!((told.made.as_str(), told.proved.as_str()), ("I made it dark.\n- Night 2 is set. [1.1]", "Night 2 is there. [1.1]"));
        assert_eq!(told.taken_out, ["5 colours were changed. (5 is not in the record of 1.1)", "I looked 9 times. (9 is not in the record of 1.1)"]);
    }
}
