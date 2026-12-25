//! shown.rs: what the super agent tells the canvas of its tasks, in the plain form of `crate::tasks`: what needs the
//! person, each that goes on, and what is done. What is opened of one is `opened.rs`'s. Read from their files, so what
//! is shown is what is kept; only what goes on at this moment is from `now.rs`. (A task is a `Quest` in the code.)
//!
//! ```text
//!   quests/*.md ─► not done? ─► needs an answer, or went wrong ─► Told::questions ┐
//!       │             │     └─► Told::tasks, each with its parts                   ├─► tasks::Shown ─► the page
//!       │             └ done ─► Told::done                                         │
//!       └ the open one ─► opened.rs ─► Told::open                                  ┘
//! ```

use std::collections::BTreeSet;
use std::sync::Arc;

use chat::job::rounds::{Came, Round, Rounds, shown as number};
use chat::job::{InTurn, Item, Job, Next, State, Why};
use chat::quest::asks::{Does, Question, Thing};
use chat::quest::depth::{About, Part as Passage, Record as Whole};
use chat::quest::cycle::Watching;
use chat::quest::how::How;
use chat::quest::parts::key;
use chat::quest::watch::{Sign, short};
use chat::quest::work::Rest;
use chat::quest::{self, Nudge, Quest, Turn, shape};
use chat::which;
use dry_core::Record;
use dry_core::ui::{Language, Word, word};
use engine::cycle::{Request, cycle};
use engine::Store as Files;

use super::now::{Doing, Goes, Now};
use crate::moments;
use crate::tasks::{Bar, Known, LEAD, Open, Opened, Part, Place, SAID_BACK, Shown, Step, Task, Told, Went, some};

/// How many of the last rounds have a bar, beside how it was before and the best: more do not stand beside each other
/// on a phone.
const BARS: usize = 5;
/// How often work with nothing handed in is looked at before its line says how long it takes.
const LONG: usize = 3;
/// The most letters of what a model writes, the last of them: on the place of one of several parts, and on a task's own.
const HEARD: usize = 44;
const HEARD_ALONE: usize = 90;
/// The longest title of a task, in letters.
const TITLE: usize = 72;
/// The same, where more is said behind it.
const BRIEFLY: usize = 28;
/// As many words as the name of an item has.
const NAME: usize = 5;
/// The most letters of what is told of one thing.
pub(super) const SAID: usize = 220;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Depth {
    #[default]
    Nutshell,
    Dive,
    DeepDive,
}

impl Depth {
    const EVERY: [(Depth, &str); 3] = [(Depth::Nutshell, "nutshell"), (Depth::Dive, "dive"), (Depth::DeepDive, "deep dive")];

    /// Written as a person or a model writes it: `deep-dive` is `deep dive`.
    pub fn named(name: &str) -> Result<Depth, String> {
        let name = name.trim().to_lowercase().replace(['-', '_'], " ");
        let found = Depth::EVERY.iter().find(|(_, known)| *known == name).map(|(depth, _)| *depth);
        found.ok_or_else(|| format!("{name}: no such depth; there are nutshell, dive and deep dive"))
    }

    pub fn parts(self, whole: &Whole) -> Vec<Passage> {
        match self {
            Depth::Nutshell => vec![Passage { about: About::Nutshell, item: None, words: whole.nutshell() }],
            Depth::Dive => whole.dive(),
            Depth::DeepDive => whole.deep_dive(),
        }
    }
}

/// What `Shown::of` goes by beside the files.
pub struct By<'a> {
    pub opened: &'a Opened,
    pub place: Place,
    pub now: &'a Now,
    /// Why a quest rests, as the one who works on them last heard (`quests::Runs`).
    pub rests: &'a dyn Fn(&str) -> Option<Rest>,
    /// The question that stands there whole while the person writes: no other takes its place then.
    pub held: Option<&'a str>,
    /// The time it is, which every clock on the page goes by.
    pub time: moments::Time,
    pub say: &'static Language,
}

/// These, as the list on every other page needs them: nothing of what is done is read.
pub fn listed(files: &Arc<dyn Files>, by: &By, names: &[String]) -> Shown {
    let mut going: Vec<Quest> = names.iter().filter_map(|name| quest::quest(files, name).ok()).filter(|quest| quest.ended.is_none()).collect();
    going.sort_by(|one, other| one.began.cmp(&other.began));
    let page = Page { files, by, say: by.say };
    Shown::listed(&going.iter().map(|quest| page.task(&page.looped(quest))).collect::<Vec<_>>(), by.opened, by.say)
}

/// All that the page has of them.
pub fn of(files: &Arc<dyn Files>, by: &By, notes: &mut Vec<String>) -> Shown {
    let say = by.say;
    // Files of the person's that are not used, both of which its work goes by.
    let refused = [cycle::<Request>(files.as_ref()).1, cycle::<Watching>(files.as_ref()).1].into_iter().flatten().chain(shape::refused(files));
    notes.extend(refused.map(|problem| say.fill(word::CHAT_FILE_REFUSED, &[("problem", &problem.to_string())])));
    let mut every: Vec<Quest> = Vec::new();
    for name in quest::quests(files).unwrap_or_default() {
        match quest::quest(files, &name) {
            Ok(one) => every.push(one),
            Err(problem) => notes.push(problem.to_string()),
        }
    }
    let (mut done, mut going): (Vec<Quest>, Vec<Quest>) = every.into_iter().partition(|quest| quest.ended.is_some());
    going.sort_by(|one, other| one.began.cmp(&other.began));
    done.sort_by(|one, other| other.ended.cmp(&one.ended));
    let page = Page { files, by, say };
    let loops: Vec<Loop> = going.iter().map(|quest| page.looped(quest)).collect();
    let questions: Vec<Record> = going.iter().filter_map(|quest| Some(Record { id: quest.name.clone(), values: page.needs(quest)? })).collect();
    let is_open = |quest: &Quest| by.opened.quest.as_ref() == Some(&quest.name);
    let ended = done.iter().find(|quest| is_open(quest)).map(|quest| page.looped(quest));
    let open = match loops.iter().chain(&ended).find(|one| is_open(one.quest)) {
        Some(one) => page.open(one, questions.iter().find(|question| question.id == one.quest.name)),
        None if by.opened.quest.as_deref() == Some(LEAD) => page.lead(going.iter().chain(&done).collect()),
        None => Open::default(),
    };
    let known = match by.now.as_of().filter(|_| by.place == Place::Elsewhere) {
        _ if !by.now.is_known() => Known::Not,
        Some(time) => Known::AsOf(time.to_string()),
        None => Known::Now,
    };
    let told = Told {
        tasks: loops.iter().map(|one| page.task(one)).collect(),
        questions,
        done: done.iter().take(by.opened.most_done()).map(|quest| page.done(quest, is_open(quest))).collect(),
        every_done: done.len(),
        place: by.place.clone(),
        known,
        open,
    };
    Shown::of(told, by.opened, by.held, say)
}

/// A task, with what is known of it.
pub(super) struct Loop<'a> {
    pub quest: &'a Quest,
    pub whole: Option<Whole>,
    /// Those who work on it by the record: several, where it is made side by side. And what goes on at this moment.
    pub turns: Vec<&'a Turn>,
    pub now: Option<&'a Goes>,
    /// The item the code measures: nobody has it then.
    pub measured: Option<(String, usize)>,
    pub off: Option<&'a Nudge>,
}

impl Loop<'_> {
    pub fn is_measured(&self, job: &Job, n: usize) -> bool {
        self.measured.as_ref().is_some_and(|(name, measured)| *name == job.name && *measured == n)
    }

    /// Whoever has this item now.
    pub fn turn(&self, job: &Job, n: usize) -> Option<&Turn> {
        self.turns.iter().copied().rfind(|turn| turn.job == job.name && turn.item == n)
    }

    pub fn does(&self, turn: &Turn) -> Option<&Doing> {
        self.now?.of(&turn.chat)
    }

    /// This one is answered, or runs a command, at this moment. Whoever asks whether a thing may be done waits, and is
    /// still at work by the record.
    fn is_at(&self, turn: &Turn) -> bool {
        !self.is_asked(turn) && self.does(turn).is_some_and(Doing::is_at_work)
    }

    /// It waits for a yes to something it wants to do.
    fn is_asked(&self, turn: &Turn) -> bool {
        let is_its = |question: &Question| question.about.as_ref().is_none_or(|(job, n)| (job, *n) == (&turn.job, turn.item));
        self.quest.questions.iter().any(|question| question.is_open() && question.thing.is_some() && is_its(question))
    }

    /// The code's own measuring goes on.
    fn is_measuring(&self) -> bool {
        let (job, n) = match &self.measured { Some(measured) => measured, None => return false };
        let is_asked = self.quest.questions.iter().any(|question| question.is_open() && question.thing.is_some());
        !is_asked && self.now.and_then(|now| now.at.get(&key(job, *n))).is_some_and(Doing::is_at_work)
    }

    fn is_at_work(&self) -> bool {
        self.is_measuring() || self.turns.iter().any(|turn| self.is_at(turn))
    }
}

pub(super) struct Page<'a> {
    pub files: &'a Arc<dyn Files>,
    pub by: &'a By<'a>,
    pub say: &'static Language,
}

/// Whether a model asks it, with answers of its own.
fn is_asked(question: &Question) -> bool {
    question.thing.is_none() && question.answers.iter().all(|answer| answer.does == Does::Nothing)
}

/// The short name it was given; until then the first line of what they said, cut where it is longer than a title.
pub fn title(quest: &Quest) -> String {
    name(quest, TITLE)
}

/// The same, before something that is said of it: the person's own words are cut sooner there, so that what is said is seen.
fn briefly(quest: &Quest) -> String {
    name(quest, BRIEFLY).trim_end_matches('.').to_string()
}

fn name(quest: &Quest, most: usize) -> String {
    if let Some(called) = &quest.called {
        return called.clone();
    }
    let line = quest.wants.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or(&quest.name);
    let cut: String = line.chars().take(most).collect();
    if cut.len() < line.len() {
        // At the end of a word, where there is one.
        let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(words, _)| words);
        format!("{}…", cut.trim_end_matches(['.', ',', ' ', '…']))
    } else {
        cut
    }
}

/// What an item is called in a few words: its first ones.
pub(super) fn called(item: &Item) -> String {
    let words: Vec<&str> = item.what.split_whitespace().collect();
    let name = words[..words.len().min(NAME)].join(" ");
    if words.len() > NAME { format!("{}…", name.trim_end_matches([',', ';', ':', '…'])) } else { name.trim_end_matches('.').to_string() }
}

/// Whether this round has a better number than the one it was made from, by however little.
fn is_better(rounds: &Rounds, round: usize) -> bool {
    let numbers = rounds.number_of(round).zip(rounds.each.get(round).and_then(|round| rounds.number_of(round.from)));
    numbers.is_some_and(|(number, before)| if rounds.is_more_better { number > before } else { number < before })
}

/// The round that the best has its number from: those kept after it were right, and no better.
fn made_the_number(rounds: &Rounds) -> usize {
    rounds.led_to_the_best().into_iter().rfind(|round| is_better(rounds, *round)).unwrap_or(rounds.best())
}

/// These words with no `[1.2]` in them: what each rests on is said where it can be opened.
pub(super) fn alone(words: &str) -> String {
    let mut parts = words.split('[');
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |said, part| match part.split_once(']') {
        Some((names, rest)) if names.starts_with(|letter: char| letter.is_ascii_digit()) => format!("{}{rest}", said.trim_end()),
        _ => format!("{said}[{part}"),
    })
}

/// `14:21` of the whole time.
pub(super) fn time(at: &str) -> String {
    at.split_once('T').and_then(|(_, time)| time.get(..5)).unwrap_or_default().to_string()
}

/// Why it could not go on by itself.
fn went_wrong(quest: &Quest) -> Option<&String> {
    quest.stopped.as_ref().filter(|why| !why.is_empty())
}

impl Page<'_> {
    // ── What the code says, in the app's language ────────────────────────

    /// A role that ships by its name in the app's language; one the person or the super agent made, as they called it.
    pub(super) fn role(&self, name: &str) -> String {
        let known = match name {
            "app" => word::QUESTS_ROLE_APP,
            "builder" => word::QUESTS_ROLE_BUILDER,
            "designer" => word::QUESTS_ROLE_DESIGNER,
            "summary" => word::QUESTS_ROLE_SUMMARY,
            "super-agent" => word::QUESTS_ROLE_SUPER_AGENT,
            "tester" => word::QUESTS_ROLE_TESTER,
            _ => return name.to_string(),
        };
        self.say.say(known).to_string()
    }

    /// What was off. (One that was kept before `what` was is said as it was kept.)
    pub(super) fn off(&self, nudge: &Nudge) -> String {
        let known = match nudge.sign {
            _ if nudge.what.is_empty() => return short(&nudge.fact, SAID),
            Sign::SameResult => word::QUESTS_OFF_SAME_RESULT,
            Sign::SameError => word::QUESTS_OFF_SAME_ERROR,
            Sign::MoreThanOne => word::QUESTS_OFF_MORE_THAN_ONE,
            Sign::NothingMoves => word::QUESTS_OFF_NOTHING_MOVES,
            Sign::Outside => word::QUESTS_OFF_OUTSIDE,
            Sign::OnlySaid => word::QUESTS_OFF_ONLY_SAID,
            Sign::Full => word::QUESTS_OFF_FULL,
            Sign::NoAnswer => word::QUESTS_OFF_NO_ANSWER,
        };
        self.say.fill(known, &[("what", &short(&nudge.what, SAID))])
    }

    /// Why something could not go on: by the sign that was seen, where it is one, else in the words of whoever says it.
    pub(super) fn why(&self, quest: &Quest, why: &str) -> String {
        quest.nudges.iter().rfind(|nudge| nudge.fact == why).map_or(why.to_string(), |nudge| self.off(nudge))
    }

    /// How a turn ended, or what was done about a sign.
    pub(super) fn how(&self, words: &str) -> String {
        let Some((how, more)) = How::read(words) else { return short(words, SAID) };
        let known = match how {
            How::HandedIn => word::QUESTS_CAME_HANDED_IN,
            How::Right => word::QUESTS_CAME_RIGHT,
            How::Wrong => word::QUESTS_CAME_WRONG,
            How::CannotBeTried => word::QUESTS_CAME_CANNOT,
            How::Stopped => word::QUESTS_CAME_STOPPED,
            How::Closed => word::QUESTS_CAME_CLOSED,
            How::BrokeOff => word::QUESTS_CAME_BROKE_OFF,
            How::Decided => word::QUESTS_CAME_DECIDED,
            How::Said => word::QUESTS_CAME_SAID,
            How::Told => word::QUESTS_CAME_TOLD,
            How::Split => word::QUESTS_CAME_SPLIT,
            How::NewMember => word::QUESTS_CAME_NEW,
            How::Again => word::QUESTS_CAME_AGAIN,
            How::GivenUp => word::QUESTS_CAME_GIVEN_UP,
            How::Asked => word::QUESTS_CAME_ASKED,
            How::TakenBack => word::QUESTS_CAME_TAKEN_BACK,
            How::Role => return self.say.fill(word::QUESTS_CAME_ROLE, &[("who", &self.role(more))]),
            How::Model => return self.say.fill(word::QUESTS_CAME_MODEL, &[("who", more)]),
        };
        if matches!(how, How::Said | How::Told) { self.say.fill(known, &[("what", &short(more, SAID))]) } else { self.say.say(known).to_string() }
    }

    /// What was done about what was off. (What it was told begins with what was off, which stands there already.)
    pub(super) fn did(&self, nudge: &Nudge) -> String {
        let told = nudge.did.strip_prefix(&How::Told.with(&nudge.fact)).map(|rest| How::Told.with(rest.trim_start()));
        self.how(told.as_deref().unwrap_or(&nudge.did))
    }

    // ── What needs the person ────────────────────────────────────────────

    /// The question of this quest that waits longest, or why it could not go on.
    fn needs(&self, quest: &Quest) -> Option<Vec<(String, String)>> {
        let wrong = went_wrong(quest).map(|why| self.went_wrong(quest, why));
        // (Stopped by the person, it waits for them alone to go on: that is no question.)
        let asks = || quest.questions.iter().enumerate().find(|(_, question)| question.is_open()).filter(|_| quest.stopped.is_none()).map(|(n, question)| self.question(quest, n, question));
        let mut values = wrong.or_else(asks)?;
        // Who waits for the answer is in the window that does the work.
        if self.by.place == Place::Elsewhere {
            values.retain(|(name, _)| !name.starts_with("answer-") && !name.starts_with("advised-") && !matches!(name.as_str(), "go-on" | "forget"));
            values.push(("where".to_string(), self.say.say(word::QUESTS_WHERE).to_string()));
        }
        Some(values)
    }

    fn went_wrong(&self, quest: &Quest, why: &str) -> Vec<(String, String)> {
        some([
            ("quest", Some(quest.name.clone())),
            ("title", Some(title(quest))),
            ("asks", Some(format!("{}: {}", briefly(quest), self.say.fill(word::QUESTS_WRONG, &[("why", why)])))),
            ("go-on", Some(self.say.say(word::QUESTS_GO_ON).into())),
            ("forget", Some(self.say.say(word::QUESTS_FORGET).into())),
        ])
    }

    fn question(&self, quest: &Quest, n: usize, question: &Question) -> Vec<(String, String)> {
        let say = self.say;
        let about = question.about.as_ref().and_then(|(job, n)| chat::job::job(self.files, job).ok()?.items.get(n - 1).cloned());
        let has_a_better_one = about.as_ref().and_then(|item| item.rounds.as_ref()).is_some_and(|rounds| rounds.best() > 0);
        let item = about.map(|item| item.what);
        let about = |word: Word| say.fill(word, &[("item", item.as_deref().unwrap_or_default())]);
        let is_untried = question.answers.iter().any(|answer| answer.does == Does::Untried);
        let is_asked = is_asked(question);
        let asks = match &question.thing {
            Some(_) => say.fill(word::QUESTS_MAY_OF, &[("task", &briefly(quest))]),
            None => format!("{}: {}", briefly(quest), self.asks(question, item.as_deref())),
        };
        let why = match &question.thing {
            Some(_) => item.as_ref().map_or(say.say(word::QUESTS_NEEDS_IT_ALL).to_string(), |_| about(word::QUESTS_NEEDS_IT)),
            None => self.why(quest, &question.why),
        };
        let (thing, size, lines) = question.thing.as_ref().map_or((None, None, None), |thing| self.in_short(thing));
        let words = |at: usize| self.answer(question, at);
        let kind = question.thing.as_ref().and_then(|thing| thing.kind.clone()).unwrap_or_default();
        let to = |at: usize| {
            let answer = &question.answers[at];
            let known = match answer.does {
                Does::Yes => word::QUESTS_TO_YES,
                Does::YesForThisQuest => return say.fill(word::QUESTS_TO_YES_QUEST, &[("kind", &kind)]),
                Does::No => word::QUESTS_TO_NO,
                Does::Again if is_untried => word::QUESTS_TO_TRY_AGAIN,
                Does::Again => word::QUESTS_TO_AGAIN,
                Does::Untried => word::QUESTS_TO_LEAVE_UNTRIED,
                Does::Nothing if !is_asked && has_a_better_one => word::QUESTS_TO_LEAVE_BEST,
                Does::Nothing if !is_asked => word::QUESTS_TO_LEAVE,
                Does::Nothing => return answer.to.clone(),
            };
            say.say(known).to_string()
        };
        let line = |at: usize| Some(to(at)).filter(|to| !to.is_empty()).map_or(words(at), |to| format!("{}: {to}", words(at)));
        let advised = (question.advises < question.answers.len()).then(|| say.fill(word::QUESTS_ADVISED, &[("answer", &words(question.advises))]));
        let leads: Vec<String> = (0..question.answers.len()).map(line).chain(advised).collect();
        let meanwhile = self.goes_on_beside(quest, question).or_else(|| question.meanwhile.clone()).map_or(say.say(word::QUESTS_MEANWHILE_NOTHING).to_string(), |item| say.fill(word::QUESTS_MEANWHILE, &[("item", &item)]));
        let mut values = some([
            ("quest", Some(quest.name.clone())),
            ("title", Some(title(quest))),
            ("asks", Some(asks)),
            ("thing", thing),
            ("size", size),
            ("lines-title", lines.as_ref().map(|_| say.say(word::QUESTS_SEE_IT).into())),
            ("lines", lines),
            ("question", Some((n + 1).to_string())),
            ("why-title", Some(say.say(word::QUESTS_WHY).into())),
            ("why", Some(why)),
            ("leads", Some(leads.join("\n"))),
            ("meanwhile", Some(meanwhile)),
        ]);
        values.extend((0..question.answers.len()).map(|at| (format!("{}-{}", if at == question.advises { "advised" } else { "answer" }, at + 1), words(at))));
        values
    }

    /// What is wanted, how large it is, and its lines. A command stands there whole; of a change of the app what it is
    /// and how large, and the rest behind a press.
    fn in_short(&self, thing: &Thing) -> (Option<String>, Option<String>, Option<String>) {
        let (what, lines) = match (thing.shown.starts_with("run"), thing.shown.split_once('\n')) {
            (false, Some(parts)) => parts,
            _ => return (Some(thing.shown.clone()), None, None),
        };
        let size = self.count(lines.lines().count(), word::QUESTS_CHANGES_ONE, word::QUESTS_CHANGES);
        (Some(what.trim_end_matches(':').to_string()), Some(size), Some(lines.to_string()))
    }

    /// What it asks. What the code asks is said in the app's language; what a model asks, in the words it chose.
    fn asks(&self, question: &Question, item: Option<&str>) -> String {
        let known = match &question.thing {
            Some(_) => return self.say.say(word::QUESTS_MAY).to_string(),
            None if is_asked(question) => return question.what.clone(),
            None if question.answers.iter().any(|answer| answer.does == Does::Untried) => word::QUESTS_UNTRIED,
            None => word::QUESTS_STUCK,
        };
        self.say.fill(known, &[("item", item.unwrap_or_default())])
    }

    /// One of its answers, in the same way.
    fn answer(&self, question: &Question, at: usize) -> String {
        let Some(answer) = question.answers.get(at) else { return String::new() };
        let known = match answer.does {
            Does::Yes => word::QUESTS_YES,
            Does::YesForThisQuest => word::QUESTS_YES_QUEST,
            Does::No => word::QUESTS_NO,
            Does::Again => word::QUESTS_AGAIN,
            Does::Untried => word::QUESTS_LEAVE,
            Does::Nothing if !is_asked(question) => word::QUESTS_LEAVE,
            Does::Nothing => return answer.words.clone(),
        };
        self.say.say(known).to_string()
    }

    /// The item that somebody works on while this question waits: another than it is about, and none that waits for a
    /// yes of its own.
    fn goes_on_beside(&self, quest: &Quest, question: &Question) -> Option<String> {
        let is_asked = |turn: &&Turn| quest.questions.iter().chain([question]).any(|one| one.is_open() && one.about.as_ref().is_some_and(|(job, n)| (job, *n) == (&turn.job, turn.item)));
        let turn = quest.turns.iter().filter(|turn| turn.ended.is_none() && turn.item > 0).find(|turn| !is_asked(turn))?;
        Some(chat::job::job(self.files, &turn.job).ok()?.items.get(turn.item - 1)?.what.clone())
    }

    // ── A loop that goes on ──────────────────────────────────────────────

    pub(super) fn count(&self, count: usize, one: Word, many: Word) -> String {
        if count == 1 { self.say.say(one).to_string() } else { self.say.fill(many, &[("count", &count.to_string())]) }
    }

    pub(super) fn looped<'a>(&'a self, quest: &'a Quest) -> Loop<'a> {
        let whole = Whole::listed(self.files, &quest.name).ok();
        let turns: Vec<&Turn> = quest.turns.iter().filter(|turn| turn.ended.is_none() && quest.stopped.is_none()).collect();
        let measures = |job: &Job| job.ready().into_iter().find(|next| matches!(next, Next::Measure(_))).map(|next| (job.name.clone(), next.item()));
        let measured = whole.iter().flat_map(|whole| &whole.jobs).rfind(|job| job.summary.is_none()).filter(|_| turns.is_empty() && quest.stopped.is_none()).and_then(measures);
        let now = self.by.now.of(&quest.name).filter(|_| !turns.is_empty() || measured.is_some());
        // Something was off with an item that is worked on, and it is not known to be over.
        let is_of = |nudge: &&Nudge| turns.iter().any(|turn| (&turn.job, turn.item) == (&nudge.job, nudge.item)) && nudge.helped != Some(true);
        let off = quest.nudges.iter().rfind(is_of);
        Loop { quest, whole, turns, now, measured, off }
    }

    /// That the one who works now has gone on for long with nothing handed in. No number of steps ends work,
    /// so the person is told, and it is theirs to stop.
    pub(super) fn long(&self, quest: &Quest, turn: &Turn) -> Option<String> {
        // The fact of each begins with how many calls were made since the one before.
        let calls = |nudge: &Nudge| nudge.fact.split(' ').next()?.parse::<usize>().ok();
        let looks: Vec<usize> = quest.nudges.iter().filter(|nudge| nudge.chat == turn.chat && nudge.sign == Sign::NothingMoves).filter_map(calls).collect();
        (looks.len() >= LONG).then(|| self.say.fill(word::QUESTS_LONG, &[("calls", &looks.iter().sum::<usize>().to_string())]))
    }

    /// Why what could be made side by side is made one after another.
    pub(super) fn in_turn(&self, why: InTurn) -> String {
        let why = match why {
            InTurn::Model => word::QUESTS_IN_TURN_MODEL,
            InTurn::Folder => word::QUESTS_IN_TURN_FOLDER,
            InTurn::Asks => word::QUESTS_IN_TURN_ASKS,
            InTurn::Size => word::QUESTS_IN_TURN_SIZE,
            InTurn::Room => word::QUESTS_IN_TURN_ROOM,
            InTurn::Measure => word::QUESTS_IN_TURN_MEASURE,
        };
        self.say.fill(word::QUESTS_IN_TURN, &[("why", self.say.say(why))])
    }

    /// What goes on at this moment, with a clock. None where that is not known, or it waits for its turn to change the app.
    fn at_the_moment(&self, one: &Loop, turn: &Turn) -> Option<String> {
        let doing = one.does(turn).filter(|doing| doing.waits.is_none())?;
        let model = self.model(turn).filter(|_| turn.model != which::THE_APPS);
        Some(moments::now(&doing.moment, self.by.time, model.as_deref(), self.say))
    }

    /// Its model was asked, and nothing was heard of it for long.
    fn is_quiet(&self, one: &Loop, turn: &Turn) -> bool {
        one.does(turn).is_some_and(|doing| doing.waits.is_none() && moments::is_quiet(&doing.moment, self.by.time))
    }

    fn has_a_quiet_one(&self, one: &Loop) -> bool {
        one.turns.iter().any(|turn| self.is_quiet(one, turn))
    }

    /// Under it, what there is to see of it.
    pub(super) fn says_now(&self, one: &Loop, turn: &Turn, most: usize) -> Option<String> {
        moments::words(&one.does(turn)?.moment, most, self.say)
    }

    pub(super) fn minutes(&self, since: &str) -> Option<u32> {
        moments::seconds(since, self.by.time).map(|seconds| seconds / 60).filter(|minutes| *minutes > 0)
    }

    /// The job that goes on, else the last there was: its items, each of what one was split into in its place.
    pub(super) fn listed<'b>(&self, one: &'b Loop) -> Vec<(&'b Job, usize, &'b Item)> {
        let jobs = one.whole.iter().flat_map(|whole| &whole.jobs);
        let job = jobs.clone().rfind(|job| job.summary.is_none()).or_else(|| jobs.clone().next_back());
        job.into_iter().flat_map(|job| job.numbered().map(move |(n, item)| (job, n, item))).filter(|(.., item)| item.parts().is_empty()).collect()
    }

    /// Those of them that have a place on the map. (How something is measured is a means: once it is there, only what it
    /// measures has one.)
    pub(super) fn placed<'b>(&self, one: &'b Loop) -> Vec<(&'b Job, usize, &'b Item)> {
        let listed = self.listed(one);
        let is_means = |job: &Job, n: usize, item: &Item| matches!(item.state, State::Done { .. }) && job.items.iter().any(|other| other.rounds.as_ref().is_some_and(|rounds| rounds.measured_by == n));
        listed.into_iter().filter(|(job, n, item)| !is_means(job, *n, item)).collect()
    }

    // ── Who works on it ──────────────────────────────────────────────────

    /// How whoever's turn it is stands: a yes is waited for, somebody is answered, or waits.
    fn at(&self, one: &Loop, turn: &Turn) -> &'static str {
        if one.is_asked(turn) { "you" } else if one.is_at(turn) { "now" } else { "waits" }
    }

    /// Who makes this item, who tries it, and how each stands: the sign, and the name.
    pub(super) fn makers(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> Vec<(&'static str, String)> {
        let turn = one.turn(job, n);
        let is_stopped = one.quest.stopped.is_some();
        let is_next = |next: Next| !is_stopped && job.ready().contains(&next);
        let maker = match &item.state {
            State::ToBeTried { .. } | State::Done { .. } | State::NotTried { .. } => "made",
            State::Stuck { .. } => "stuck",
            State::Left { .. } => "left",
            _ if let Some(turn) = turn.filter(|turn| !turn.is_trying) => self.at(one, turn),
            _ if one.is_measured(job, n) => "made",
            _ if is_stopped => "off",
            _ if item.why_again().is_some() => "again",
            // (What nobody has begun waits for nothing yet.)
            _ if item.was_begun() && (is_next(Next::Do(n)) || is_next(Next::Copy(n))) => "waits",
            _ => "next",
        };
        let tester = match &item.state {
            State::Done { .. } => "good",
            State::NotTried { .. } => "untried",
            _ if let Some(turn) = turn.filter(|turn| turn.is_trying) => self.at(one, turn),
            State::ToBeTried { .. } if is_next(Next::Try(n)) || is_next(Next::Compare(n)) => "waits",
            State::ToBeTried { .. } => "next",
            _ if matches!(item.why_again(), Some(Why::Found(_))) => "wrong back",
            _ => "next",
        };
        let mut makers = vec![(maker, self.role(&item.role))];
        if item.rounds.is_some() {
            let is_measuring = one.is_measured(job, n);
            // (Its number sends it back to be made once more.)
            makers.push((if is_measuring && one.is_measuring() { "now back" } else if is_measuring { "waits back" } else { "next back" }, self.say.say(word::QUESTS_MEASURED).to_string()));
        }
        makers.push((tester, self.role(item.tried_by.as_deref().unwrap_or("tester"))));
        makers
    }

    /// The super agent's own turn in it: at its beginning, in between, and at its end.
    fn leads(&self, one: &Loop) -> &'static str {
        one.turns.iter().find(|turn| turn.item == 0).map_or("next", |turn| self.at(one, turn))
    }

    /// How an item stands at this moment, after which round of it goes on while somebody is at it.
    pub(super) fn stands(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> String {
        let now = self.stands_now(one, job, n, item);
        let waits = one.turn(job, n).is_some_and(|turn| one.is_asked(turn) || one.does(turn).is_some_and(|doing| doing.waits.is_some()));
        let is_going = one.turn(job, n).is_some() && !waits || one.is_measured(job, n);
        let round = item.rounds.as_ref().filter(|rounds| is_going && !rounds.each.is_empty() && !matches!(item.state, State::Done { .. }));
        round.map(|rounds| self.round(rounds.each.len())).into_iter().chain([now]).collect::<Vec<_>>().join(" · ")
    }

    /// How an item stands at this moment, in a few words.
    pub(super) fn stands_now(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> String {
        let say = |word: Word| self.say.say(word).to_string();
        if let Some(turn) = one.turn(job, n) {
            let waits = one.does(turn).and_then(|doing| doing.waits.clone());
            let now = self.at_the_moment(one, turn);
            return match (self.at(one, turn), waits) {
                ("you", _) => say(word::QUESTS_WAITS),
                (_, Some(waits)) => waits,
                ("waits", _) if (self.by.rests)(&one.quest.name) == Some(Rest::InUse) => say(word::QUESTS_WAITS_FOLDER),
                (..) if let Some(now) = now => now,
                ("waits", _) => say(word::QUESTS_RESTS),
                _ => {
                    let does = match (turn.is_trying, item.why_again()) {
                        (true, _) => word::QUESTS_IS_TRIED,
                        (_, Some(_)) => word::QUESTS_IS_MADE_AGAIN,
                        _ => word::QUESTS_IS_MADE,
                    };
                    let long = self.minutes(&turn.began).map(|minutes| self.say.fill(word::QUESTS_MINUTES, &[("minutes", &minutes.to_string())]));
                    [Some(say(does)), long].into_iter().flatten().collect::<Vec<_>>().join(" · ")
                }
            };
        }
        let is_asked = one.quest.questions.iter().any(|question| question.is_open() && question.about.as_ref().is_some_and(|(name, at)| (name, *at) == (&job.name, n)));
        match &item.state {
            State::Done { .. } => say(word::QUESTS_SIGN_GOOD),
            State::NotTried { .. } => say(word::QUESTS_SIGN_UNTRIED),
            State::Left { .. } => say(word::QUESTS_LEFT),
            _ if is_asked => say(word::QUESTS_WAITS),
            State::Stuck { .. } => say(word::QUESTS_SIGN_STUCK),
            _ if one.quest.stopped.is_some() => say(word::QUESTS_STOPPED),
            _ if one.is_measured(job, n) => say(word::QUESTS_IS_MEASURED),
            State::ToBeTried { .. } => say(word::QUESTS_WAITS_TESTER),
            _ => match item.needs.iter().find(|needs| !job.is_closed(**needs)) {
                Some(needs) => self.say.fill(word::QUESTS_AFTER, &[("item", &called(&job.items[needs - 1]))]),
                None if one.turns.is_empty() && !item.was_begun() && item.why_again().is_none() => say(word::QUESTS_NOT_BEGUN),
                None => say(word::QUESTS_IN_ITS_TURN),
            },
        }
    }

    /// Why an item is made once more, in words.
    pub(super) fn again(&self, item: &Item) -> Option<String> {
        if matches!(item.state, State::Done { .. } | State::Left { .. }) {
            return None;
        }
        Some(match item.why_again()? {
            Why::SentBack(why) => self.say.fill(word::QUESTS_SENT_BACK, &[("what", &short(why, SAID))]),
            Why::Found(what) => self.say.fill(word::QUESTS_FOUND, &[("what", &short(what, SAID))]),
        })
    }

    /// How all of a task stands, in a few words.
    pub(super) fn stands_whole(&self, one: &Loop) -> String {
        let say = |word: Word| self.say.say(word).to_string();
        let quest = one.quest;
        let items = self.placed(one);
        match &quest.stopped {
            Some(why) if !why.is_empty() => return say(word::QUESTS_WAITS),
            Some(_) if (self.by.rests)(&quest.name).is_none() && self.by.place != Place::Elsewhere && quest.turn().is_some() => return say(word::QUESTS_STOPPING),
            Some(_) => return say(word::QUESTS_STOPPED),
            None => {}
        }
        if quest.questions.iter().any(Question::is_open) && !one.is_at_work() {
            return say(word::QUESTS_WAITS);
        }
        if let Some(turn) = one.turns.iter().find(|turn| turn.item == 0) {
            let does = say(if turn.job.is_empty() { word::QUESTS_BEGINS } else { word::QUESTS_DECIDES });
            return [Some(does), self.at_the_moment(one, turn)].into_iter().flatten().collect::<Vec<_>>().join(" · ");
        }
        match &items[..] {
            [] => say(word::QUESTS_NOT_BEGUN),
            [(job, n, item)] => self.stands(one, job, *n, item),
            _ => {
                let good = items.iter().filter(|(.., item)| matches!(item.state, State::Done { .. })).count();
                let good = self.say.fill(word::QUESTS_GOOD_OF, &[("done", &good.to_string()), ("items", &items.len().to_string())]);
                let at = items.iter().find(|(job, n, _)| one.turn(job, *n).is_some());
                at.map_or(good.clone(), |(job, n, item)| format!("{good} · {}: {}", called(item), self.stands(one, job, *n, item)))
            }
        }
    }

    // ── What the map is told of it ───────────────────────────────────────

    /// This task in the plain form that the map reads (`tasks::Task`).
    fn task(&self, one: &Loop) -> Task {
        let quest = one.quest;
        let items = self.placed(one);
        let lead = Step { sign: self.leads(one), who: self.role("super-agent") };
        let is_again = |is: fn(&Why) -> bool| items.iter().any(|(.., item)| !matches!(item.state, State::Done { .. }) && item.why_again().is_some_and(|why| is(&why)));
        // Who has all of it now: the super agent, or who works on its only part.
        let whole = one.turns.iter().copied().find(|turn| turn.item == 0);
        let (sole, several) = match &items[..] {
            [only] => (Some(*only), &[][..]),
            several => (None, several),
        };
        let turn = whole.or(sole.and_then(|(job, n, _)| one.turn(job, n)));
        let mut steps = sole.map(|(job, n, item)| self.steps_on(one, job, n, item)).unwrap_or_default();
        steps.push(lead);
        if sole.is_some_and(|(.., item)| matches!(item.why_again(), Some(Why::SentBack(_))) && !matches!(item.state, State::Done { .. })) {
            steps.push(Step { sign: SAID_BACK, who: self.say.say(word::QUESTS_YOU).to_string() });
        }
        let needs = went_wrong(quest).is_some() || quest.stopped.is_none() && quest.questions.iter().any(Question::is_open) || self.has_a_quiet_one(one);
        Task {
            is_stopped: quest.stopped.is_some(),
            went: if one.off.is_some() { Went::Off } else if is_again(|why| matches!(why, Why::Found(_))) { Went::Wrong } else if is_again(|why| matches!(why, Why::SentBack(_))) { Went::Back } else { Went::Well },
            parts: several.iter().map(|(job, n, item)| self.part_on(one, job, *n, item)).collect(),
            whole: Part {
                id: quest.name.clone(),
                name: title(quest),
                stands: self.stands_whole(one),
                is_at_work: one.is_at_work(),
                needs,
                steps,
                why: sole.and_then(|(.., item)| self.again(item)),
                bars: sole.map(|(job, n, item)| self.bars(one, job, n, item)).unwrap_or_default(),
                says: turn.and_then(|turn| self.says_now(one, turn, HEARD_ALONE)),
                is_quiet: turn.is_some_and(|turn| self.is_quiet(one, turn)),
            },
        }
    }

    /// One of several parts.
    fn part_on(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> Part {
        let turn = one.turn(job, n);
        let is_quiet = turn.is_some_and(|turn| self.is_quiet(one, turn));
        let is_asked = one.quest.questions.iter().any(|question| question.is_open() && question.about.as_ref().is_some_and(|(name, at)| (name, *at) == (&job.name, n)));
        Part {
            id: quest::name_of(&job.name, n),
            name: called(item),
            stands: self.stands(one, job, n, item),
            is_at_work: turn.is_some_and(|turn| one.is_at(turn)) || one.is_measured(job, n) && one.is_measuring(),
            needs: is_asked || is_quiet,
            steps: self.steps_on(one, job, n, item),
            why: self.again(item),
            bars: self.bars(one, job, n, item),
            says: turn.and_then(|turn| self.says_now(one, turn, HEARD)),
            is_quiet,
        }
    }

    fn steps_on(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> Vec<Step> {
        self.makers(one, job, n, item).into_iter().map(|(sign, who)| Step { sign, who }).collect()
    }

    // ── Its rounds ───────────────────────────────────────────────────────

    pub(super) fn round(&self, round: usize) -> String {
        if round == 0 { self.say.say(word::QUESTS_BEFORE).to_string() } else { self.say.fill(word::QUESTS_IN_ROUND, &[("round", &round.to_string())]) }
    }

    /// How far its number is: `ms for 1000 orders: 690 at best, 1480 before, 500 wanted`. Of what is made new there is
    /// no number before.
    pub(super) fn rounds(&self, item: &Item) -> Option<String> {
        let rounds = item.rounds.as_ref()?;
        let best = number(rounds.number_of(rounds.best())?);
        let said = match rounds.number_of(0) {
            Some(before) => self.say.fill(word::QUESTS_ROUNDS, &[("number", &rounds.number), ("best", &best), ("before", &number(before))]),
            None => self.say.fill(word::QUESTS_ROUNDS_NEW, &[("number", &rounds.number), ("best", &best)]),
        };
        Some(match rounds.wanted {
            Some(wanted) => self.say.fill(word::QUESTS_ROUNDS_WANTED, &[("rounds", &said), ("wanted", &number(wanted))]),
            None => said,
        })
    }

    /// A line for each bar: how it was before, the best, the one that has made its number, and the last of the others;
    /// each is called by its number.
    fn bars(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> Vec<Bar> {
        let Some(rounds) = item.rounds.as_ref().filter(|rounds| !rounds.each.is_empty()) else { return Vec::new() };
        let is_tried = matches!(item.state, State::Done { .. });
        let last = rounds.each.len().saturating_sub(BARS);
        let bar = |(at, round): (usize, &Round)| {
            let sign = match (&round.came, round.number()) {
                (_, None) => "none",
                (Came::Kept, _) if at == rounds.best() && at > 0 => if is_tried { "seen" } else { "best" },
                (Came::Kept, _) => "kept",
                _ => "aside",
            };
            let called = if at == 0 { self.round(0) } else { at.to_string() };
            Bar { sign, number: round.number().map(number).unwrap_or_default(), called }
        };
        let is_shown = |(at, round): &(usize, &Round)| match *at {
            // (Nothing was there: that is no bar.)
            0 => round.number().is_some(),
            at => at >= last || at == rounds.best() || at == made_the_number(rounds),
        };
        let mut bars: Vec<Bar> = rounds.each.iter().enumerate().filter(is_shown).map(bar).collect();
        if one.is_measured(job, n) || one.turn(job, n).is_some_and(|turn| !turn.is_trying) {
            bars.push(Bar { sign: "going", number: String::new(), called: rounds.each.len().to_string() });
        }
        bars.extend(rounds.wanted.map(|wanted| Bar { sign: "wanted", number: number(wanted), called: String::new() }));
        bars
    }

    // ── What was said, made and measured ─────────────────────────────────

    /// Who of those that have this item was made for this quest alone, of what role, and what it was told.
    pub(super) fn helpers(&self, job: &Job, item: &Item) -> Option<String> {
        let line = |name: &String| {
            let one = chat::job::sub_agent(&job.who, name)?;
            let is = self.say.fill(word::QUESTS_HELPER, &[("who", &one.name), ("role", &self.role(&one.is))]);
            let told = (!one.told.is_empty()).then(|| self.say.fill(word::QUESTS_HELPER_TOLD, &[("told", &one.told)]));
            let without = (!one.without.is_empty()).then(|| self.say.fill(word::QUESTS_HELPER_WITHOUT, &[("calls", &one.without.join(", "))]));
            Some([Some(is), told, without].into_iter().flatten().collect::<Vec<_>>().join(" "))
        };
        let lines: Vec<String> = [Some(&item.role), item.tried_by.as_ref()].into_iter().flatten().filter_map(line).collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// What the person said since they gave it, to the letter: when, to all of it or with an item they sent back, and
    /// what became of it.
    pub(super) fn said_since<'a>(&self, one: &'a Loop) -> Vec<(&'a str, &'static str, String, String)> {
        let mut said: Vec<(&str, &'static str, String, String)> = one.quest.later.iter().map(|later| {
            let came = if later.is_read { String::new() } else { self.say.say(word::QUESTS_WENT_NOT_READ).to_string() };
            (later.at.as_str(), "said", self.say.fill(word::QUESTS_WENT_SAID, &[("what", &later.words)]), came)
        }).collect();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for job in one.whole.iter().flat_map(|whole| &whole.jobs) {
            // What was said at once was divided into sentences, and stands here as it was said. (A job that begins
            // with what was sent back has those of the one before it, and what they answered stands there already.)
            let times: BTreeSet<&str> = job.said.iter().filter_map(|sentence| sentence.at.as_deref()).collect();
            for at in times.into_iter().filter(|at| seen.insert(at)) {
                let here = || job.said.iter().filter(|sentence| sentence.at.as_deref() == Some(at) && sentence.came.as_deref() != Some(chat::job::ANSWERED));
                let Some(first) = here().next().filter(|_| !one.quest.later.iter().any(|later| later.at == at)) else { continue };
                let words = here().map(|sentence| sentence.words.as_str()).collect::<Vec<_>>().join(" ");
                let item = |n: &usize| job.items.get(n.wrapping_sub(1)).map(|item| format!("“{}”", item.what)).unwrap_or_default();
                if let Some(n) = &first.about {
                    let what = job.items.get(n.wrapping_sub(1)).map(|item| item.what.as_str()).unwrap_or_default();
                    said.push((at, "said", self.say.fill(word::QUESTS_WENT_SENT_BACK, &[("item", what), ("what", &words)]), String::new()));
                    continue;
                }
                let to = (!first.to.is_empty()).then(|| self.say.fill(word::QUESTS_WENT_PUT_TO, &[("items", &first.to.iter().map(item).collect::<Vec<_>>().join(", "))]));
                let came = first.came.as_ref().map_or_else(|| self.say.say(word::QUESTS_WENT_NOT_READ).to_string(), |came| short(came, SAID));
                said.push((at, "said", self.say.fill(word::QUESTS_WENT_SAID, &[("what", &words)]), [to, Some(came)].into_iter().flatten().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · ")));
            }
        }
        said
    }

    /// What each round came to.
    pub(super) fn measured<'a>(&self, one: &'a Loop) -> Vec<(&'a str, &'static str, String, String)> {
        let items = one.whole.iter().flat_map(|whole| &whole.jobs).flat_map(|job| &job.items);
        let line = |item: &'a Item, rounds: &Rounds, at: usize, round: &'a Round| {
            let (sign, came) = match &round.came {
                // (A tick is for what another found right.)
                Came::Kept if at == 0 => ("next", String::new()),
                Came::Kept if !is_better(rounds, at) => ("next", self.say.say(word::QUESTS_KEPT_MENDED).to_string()),
                Came::Kept => ("next", self.say.say(word::QUESTS_KEPT).to_string()),
                Came::NotBetter => ("next", self.say.say(word::QUESTS_NOT_BETTER).to_string()),
                Came::PutAside(why) | Came::Wrong(why) => ("again", self.say.fill(word::QUESTS_PUT_ASIDE, &[("why", &short(why, SAID))])),
            };
            let number = round.number().map(number);
            let with = [("item", item.what.as_str()), ("round", &self.round(at)), ("number", number.as_deref().unwrap_or_default())];
            let said = self.say.fill(if number.is_some() { word::QUESTS_WENT_MEASURED } else { word::QUESTS_WENT_NO_NUMBER }, &with[..if number.is_some() { 3 } else { 2 }]);
            (round.at.as_str(), sign, said, [short(&round.did, SAID), came].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · "))
        };
        items.filter_map(|item| Some((item, item.rounds.as_ref()?))).flat_map(|(item, rounds)| rounds.each.iter().enumerate().map(move |(at, round)| line(item, rounds, at, round))).collect()
    }

    /// What was made in a copy and is in the folder now.
    pub(super) fn joined<'a>(&self, one: &'a Loop) -> Vec<(&'a str, &'static str, String, String)> {
        let items = one.whole.iter().flat_map(|whole| &whole.jobs).flat_map(|job| &job.items);
        let line = |item: &'a Item| {
            let join = item.part.as_ref().filter(|part| part.is_joined)?.join.as_ref()?;
            let files = short(&join.files.join(", "), SAID);
            let how = if join.is_beside { self.say.fill(word::QUESTS_WENT_BESIDE, &[("files", &files)]) } else { files };
            Some((join.at.as_str(), "good", self.say.fill(word::QUESTS_WENT_JOINED, &[("item", &item.what)]), how))
        };
        items.filter_map(line).collect()
    }

    /// What happened in it, the first first: when, its sign, and what, with how it went.
    pub(super) fn went(&self, one: &Loop) -> Vec<(String, &'static str, String, String)> {
        let quest = one.quest;
        let what = |job: &str, n: usize| one.whole.as_ref().and_then(|whole| whole.of(job, n)).map(|item| item.what.clone()).unwrap_or_default();
        let about = |word: Word, job: &str, n: usize| self.say.fill(word, &[("item", &what(job, n))]);
        let mut went: Vec<(&str, &'static str, String, String)> = vec![(&quest.began, "said", self.say.say(word::QUESTS_WENT_GIVEN).to_string(), String::new())];
        let is_told_with_its_number = |turn: &Turn| !turn.is_trying && matches!(How::read(&turn.came), Some((How::HandedIn, _))) && one.whole.as_ref().and_then(|whole| whole.of(&turn.job, turn.item)).is_some_and(|item| item.rounds.is_some());
        for turn in quest.turns.iter().filter(|turn| turn.ended.is_some() && !is_told_with_its_number(turn)) {
            let at = turn.ended.as_deref().unwrap_or_default();
            let said = match (turn.item, turn.is_trying) {
                (0, _) => self.say.say(word::QUESTS_WENT_LEAD).to_string(),
                (n, true) => about(word::QUESTS_WENT_TRIED, &turn.job, n),
                (n, false) => about(word::QUESTS_WENT_MADE, &turn.job, n),
            };
            // (One that was stopped, or let go of, found nothing.)
            let sign = match How::read(&turn.came) {
                Some((How::Right, _)) => "good",
                Some((How::Wrong, _)) => "again",
                Some((How::CannotBeTried, _)) => "untried",
                _ => "next",
            };
            went.push((at, sign, said, format!("{}: {}", self.role(&turn.role), self.how(&turn.came))));
        }
        went.extend(quest.nudges.iter().map(|nudge| (nudge.at.as_str(), "again", about(word::QUESTS_WENT_OFF, &nudge.job, nudge.item), format!("{} · {}", self.off(nudge), self.did(nudge)))));
        let answered = quest.questions.iter().filter_map(|question| {
            let (answered, item) = (question.answered.as_ref()?, question.about.as_ref().map(|(job, n)| what(job, *n)));
            let asked = [Some(self.asks(question, item.as_deref())), question.thing.as_ref().map(|thing| thing.shown.clone())].into_iter().flatten().collect::<Vec<_>>().join(" ");
            Some((answered.at.as_str(), "said", self.say.fill(word::QUESTS_WENT_ANSWERED, &[("what", &short(&asked, SAID))]), self.answer(question, answered.with?)))
        });
        went.extend(answered);
        went.extend(self.said_since(one));
        went.extend(self.measured(one));
        went.extend(self.joined(one));
        // (Sorted as they stand: two of the same second keep their order.)
        went.sort_by(|one, other| one.0.cmp(other.0));
        went.into_iter().map(|(at, sign, what, how)| (at.to_string(), sign, what, how)).collect()
    }

    // ── What is done ─────────────────────────────────────────────────────

    fn done(&self, quest: &Quest, is_open: bool) -> Record {
        let whole = Whole::listed(self.files, &quest.name).ok();
        let numbers = whole.as_ref().map(Whole::numbers).unwrap_or_default();
        let sign = if numbers.done == numbers.items { "good" } else { "untried" };
        let values = some([("quest", Some(quest.name.clone())), ("name", Some(title(quest))), ("nutshell", whole.map(|whole| alone(&whole.nutshell()))), ("sign", Some(sign.into())), ("open", is_open.then(|| "yes".into()))]);
        Record { id: quest.name.clone(), values }
    }

    pub(super) fn part(&self, whole: &Whole, part: &Passage) -> Vec<(String, String)> {
        let heading = match part.about {
            About::Nutshell | About::Counted | About::Item => None,
            About::Answer => Some(word::QUESTS_ANSWER),
            About::Made => Some(word::QUESTS_MADE),
            About::Proved => Some(word::QUESTS_PROVED),
            About::Chosen => Some(word::QUESTS_CHOSEN),
            About::Open => Some(word::QUESTS_OPEN),
            About::YouAsked => Some(word::QUESTS_YOU_ASKED),
            About::NoWork => Some(word::QUESTS_NO_WORK),
            About::Decided => Some(word::QUESTS_DECIDED),
            About::YouWereAsked => Some(word::QUESTS_YOU_WERE_ASKED),
            About::TakenOut => Some(word::QUESTS_TAKEN_OUT),
        }
        .map(|heading| self.say.say(heading).to_string());
        let words = if part.about == About::Counted { self.counted(whole) } else { part.words.trim_start_matches("- ").replace("\n- ", "\n") };
        match part.about {
            // Every call of the super agent's, whole: opened by whoever wants it.
            About::Decided => some([("item", heading), ("record", Some(words))]),
            _ => some([("heading", heading), ("words", Some(words))]),
        }
    }

    pub(super) fn counted(&self, whole: &Whole) -> String {
        let numbers = whole.numbers();
        let [items, done, untried, stuck, open] = [numbers.items, numbers.done, numbers.not_tried, numbers.stuck, numbers.open].map(|count| count.to_string());
        let (calls, sent) = (numbers.calls.to_string(), numbers.sent.to_string());
        if whole.jobs.is_empty() {
            return self.say.fill(word::QUESTS_COUNTED_NONE, &[("calls", &calls), ("sent", &sent), ("seconds", &numbers.seconds.to_string())]);
        }
        let (minutes, seconds) = ((numbers.seconds / 60).to_string(), (numbers.seconds % 60).to_string());
        self.say.fill(word::QUESTS_COUNTED, &[("items", &items), ("done", &done), ("untried", &untried), ("stuck", &stuck), ("open", &open), ("calls", &calls), ("sent", &sent), ("minutes", &minutes), ("seconds", &seconds)])
    }
}
