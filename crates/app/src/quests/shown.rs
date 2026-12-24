//! shown.rs: the quests as the super agent's page has them: what needs the person, a loop for each that goes
//! on, what is done, and one of them opened. Read from their files, so what is shown is what is kept; only
//! what goes on at this moment is from `now.rs`.
//!
//! ```text
//!   quests/*.md ─► not done? ─► needs an answer, or went wrong ─► quest-questions: one whole, the others a line
//!       │             │     └─► loops-going, in the order they were given ◄── who is answered now (now.rs)
//!       │             └ done ─► loops-done
//!       └ the open one ─► loop-opened, loop-items, loop-went
//!                               └ done ─► loop-told too, as deep as was asked
//! ```

use std::collections::BTreeSet;
use std::sync::Arc;

use chat::job::rounds::{Came, Round, shown as number};
use chat::job::{InTurn, Item, Job, Next, State, Why};
use chat::quest::asks::{Does, Question};
use chat::quest::depth::{About, Part, Record as Whole};
use chat::quest::cycle::Watching;
use chat::quest::how::How;
use chat::quest::moment::Does as Runs;
use chat::quest::parts::key;
use chat::quest::watch::{Sign, short};
use chat::quest::work::Rest;
use chat::quest::{self, Nudge, Quest, Turn, shape};
use dry_core::Record;
use dry_core::ui::{Data, Language, Word, word};
use engine::cycle::{Request, cycle};
use engine::Store as Files;
use engine::message::seconds_since;
use serde_json::{Value, json};

use super::now::{Doing, Goes, Now};
use crate::store::Store;

/// The document the page's own view is kept as: which quest is open, how deep, and whether all that is done is listed.
const VIEW: &str = "quests";
/// How many of those that are done are listed before the rest is asked for.
const LAST_DONE: usize = 8;
/// How many of the last rounds have a bar, beside how it was before and the best: more do not stand beside each other
/// on a phone.
const BARS: usize = 5;
/// How often work with nothing handed in is looked at before its line says how long it takes.
const LONG: usize = 3;
/// The longest title of a card, in letters.
const TITLE: usize = 72;
/// How many things that happened are told of the open one, and the most letters of each.
const WENT: usize = 12;
const SAID: usize = 220;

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

    fn name(self) -> &'static str {
        Depth::EVERY.iter().find(|(depth, _)| *depth == self).map_or("", |(_, name)| name)
    }

    pub fn parts(self, whole: &Whole) -> Vec<Part> {
        match self {
            Depth::Nutshell => vec![Part { about: About::Nutshell, item: None, words: whole.nutshell() }],
            Depth::Dive => whole.dive(),
            Depth::DeepDive => whole.deep_dive(),
        }
    }
}

/// What the page has open.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub quest: Option<String>,
    pub depth: Depth,
    pub all: bool,
}

impl Opened {
    pub fn read(store: &dyn Store) -> Opened {
        let kept = store.read(VIEW).map(|found| found.tree).unwrap_or_default();
        let word = |name: &str| kept["opened"][name].as_str().filter(|word| !word.is_empty()).map(str::to_string);
        Opened { quest: word("quest"), depth: word("depth").and_then(|name| Depth::named(&name).ok()).unwrap_or_default(), all: word("all").as_deref() == Some("yes") }
    }

    pub fn keep(&self, store: &dyn Store) -> Result<(), String> {
        let opened = json!({ "quest": self.quest.as_deref().unwrap_or_default(), "depth": self.depth.name(), "all": if self.all { "yes" } else { "no" } });
        store.write(VIEW, None, &json!({ "opened": opened }), &Value::Null)
    }
}

/// Where the work on them goes on, for the page to say.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Place {
    #[default]
    Here,
    /// Here, while this page of a browser is open.
    WhileOpen,
    /// Another window, or another tab, works on them.
    Elsewhere,
    /// No model is connected.
    NoModel,
}

/// The records of the page's objects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub said: Vec<(String, String)>,
    pub questions: Vec<Record>,
    pub going: Vec<Record>,
    pub done: Vec<Record>,
    /// The open one: itself, its items, how it went, and what is told of it.
    pub opened: Vec<Record>,
    pub items: Vec<Record>,
    pub went: Vec<Record>,
    pub told: Vec<Record>,
}

/// How many quests need the person, by the records of the page.
pub fn need_you(data: &Data) -> usize {
    data.records("quest-questions").len()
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
    pub say: &'static Language,
}

impl Shown {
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
        let (all, listed) = (done.len(), if by.opened.all { done.len() } else { LAST_DONE });
        let one = |word: Word, is_there: bool| is_there.then(|| say.say(word).to_string());
        let is_none = going.is_empty() && done.is_empty();
        let note = match by.place {
            Place::NoModel => Some(word::QUESTS_NO_MODEL),
            Place::Elsewhere if !going.is_empty() => Some(word::QUESTS_ELSEWHERE),
            Place::WhileOpen if !going.is_empty() => Some(word::QUESTS_WHILE_OPEN),
            _ => None,
        };
        let questions = page.questions(&going);
        let needs = match questions.len() {
            0 => say.say(word::QUESTS_NEEDS_NONE).to_string(),
            many => page.count(many, word::QUESTS_NEEDS_ONE, word::QUESTS_NEEDS_MANY),
        };
        let said = some([
            ("needs", (!is_none).then_some(needs)),
            ("state", (!questions.is_empty()).then(|| "needs-you".into())),
            ("stand", (!loops.is_empty()).then(|| page.stand(&loops))),
            ("note", note.map(|note| say.say(note).to_string())),
            ("open-chat", one(word::QUESTS_OPEN_CHAT, by.place == Place::NoModel)),
            ("done", (all > 0).then(|| say.fill(word::QUESTS_DONE, &[("count", &all.to_string())]))),
            ("all", (all > listed).then(|| say.fill(word::QUESTS_SHOW_ALL, &[("count", &all.to_string())]))),
            ("fewer", one(word::QUESTS_SHOW_FEWER, by.opened.all && all > LAST_DONE)),
            ("nothing", one(word::QUESTS_NOTHING, is_none)),
            ("about", one(word::QUESTS_ABOUT, is_none)),
            ("sign-good", one(word::QUESTS_SIGN_GOOD, is_none)),
            ("sign-now", one(word::QUESTS_SIGN_NOW, is_none)),
            ("sign-again", one(word::QUESTS_SIGN_AGAIN, is_none)),
            ("sign-next", one(word::QUESTS_SIGN_NEXT, is_none)),
        ]);
        let mut shown = Shown { said, questions, ..Shown::default() };
        shown.done = done.iter().filter(|quest| !page.is_open(quest)).take(listed).map(|quest| page.done(quest)).collect();
        if let Some(open) = loops.iter().find(|one| page.is_open(one.quest)) {
            shown.opened = vec![page.opened(open)];
            (shown.items, shown.went) = (page.items(open, page.listed(open)), page.went(open));
        } else if let Some(quest) = done.iter().find(|quest| page.is_open(quest)) {
            shown.opened = vec![page.opened_done(quest)];
            shown.told = page.told(quest);
            let one = page.looped(quest);
            let items = one.whole.iter().flat_map(|whole| whole.items()).filter(|(.., item)| item.parts().is_empty()).collect();
            (shown.items, shown.went) = (page.items(&one, items), page.went(&one));
        }
        shown.going = loops.iter().filter(|one| !page.is_open(one.quest)).map(|one| Record { id: one.quest.name.clone(), values: one.values.clone() }).collect();
        shown
    }

    /// Its records, by the object each is of.
    pub fn objects(&self) -> [(&'static str, Vec<Record>); 8] {
        [
            ("loops-said", vec![Record { id: "loops-said".to_string(), values: self.said.clone() }]),
            ("quest-questions", self.questions.clone()),
            ("loops-going", self.going.clone()),
            ("loops-done", self.done.clone()),
            ("loop-opened", self.opened.clone()),
            ("loop-items", self.items.clone()),
            ("loop-went", self.went.clone()),
            ("loop-told", self.told.clone()),
        ]
    }

    /// The question that stands there whole.
    pub fn whole(&self) -> Option<String> {
        self.questions.iter().find(|one| one.some("title").is_some()).map(|one| one.id.clone())
    }
}

/// A quest that goes on, as its card has it.
struct Loop<'a> {
    quest: &'a Quest,
    whole: Option<Whole>,
    /// Those who work on it by the record: several, where it is made side by side. And what goes on at this moment.
    turns: Vec<&'a Turn>,
    now: Option<&'a Goes>,
    /// The item the code measures: nobody has it then.
    measured: Option<(String, usize)>,
    off: Option<&'a Nudge>,
    values: Vec<(String, String)>,
}

/// How a step stands to those beside it.
#[derive(Clone, Copy, PartialEq)]
enum Fork {
    None,
    /// Beside others, in the folder itself.
    Beside,
    /// Beside others, in a copy of its own.
    Copy,
}

impl Fork {
    /// After its sign, as the element `flow` reads it.
    fn word(self) -> &'static str {
        match self {
            Fork::None => "",
            Fork::Beside => " beside",
            Fork::Copy => " copy",
        }
    }
}

impl Loop<'_> {
    fn is_measured(&self, job: &Job, n: usize) -> bool {
        self.measured.as_ref().is_some_and(|(name, measured)| *name == job.name && *measured == n)
    }

    /// Whoever has this item now.
    fn turn(&self, job: &Job, n: usize) -> Option<&Turn> {
        self.turns.iter().copied().rfind(|turn| turn.job == job.name && turn.item == n)
    }

    fn does(&self, turn: &Turn) -> Option<&Doing> {
        self.now?.of(&turn.chat)
    }

    /// This one is answered, or runs a command, at this moment. Whoever asks whether a thing may be done waits, and is
    /// still at work by the record.
    fn is_at(&self, turn: &Turn) -> bool {
        let is_its = |question: &Question| question.about.as_ref().is_none_or(|(job, n)| (job, *n) == (&turn.job, turn.item));
        let is_asked = self.quest.questions.iter().any(|question| question.is_open() && question.thing.is_some() && is_its(question));
        !is_asked && self.does(turn).is_some_and(Doing::is_at_work)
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

struct Page<'a> {
    files: &'a Arc<dyn Files>,
    by: &'a By<'a>,
    say: &'static Language,
}

/// Whether a model asks it, with answers of its own.
fn is_asked(question: &Question) -> bool {
    question.thing.is_none() && question.answers.iter().all(|answer| answer.does == Does::Nothing)
}

/// Those that have words.
fn some<const N: usize>(values: [(&str, Option<String>); N]) -> Vec<(String, String)> {
    values.into_iter().filter_map(|(name, words)| Some((name.to_string(), words.filter(|words| !words.trim().is_empty())?))).collect()
}

/// The short name it was given; until then the first line of what they said, cut where it is longer than a title.
pub fn title(quest: &Quest) -> String {
    if let Some(called) = &quest.called {
        return called.clone();
    }
    let line = quest.wants.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or(&quest.name);
    let cut: String = line.chars().take(TITLE).collect();
    if cut.len() < line.len() {
        // At the end of a word, where there is one.
        let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(words, _)| words);
        format!("{}…", cut.trim_end_matches(['.', ',', ' ']))
    } else {
        cut
    }
}

/// These words with no `[1.2]` in them: what each rests on is said where it can be opened.
fn alone(words: &str) -> String {
    let mut parts = words.split('[');
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |said, part| match part.split_once(']') {
        Some((names, rest)) if names.starts_with(|letter: char| letter.is_ascii_digit()) => format!("{}{rest}", said.trim_end()),
        _ => format!("{said}[{part}"),
    })
}

/// `14:21` of the whole time.
fn time(at: &str) -> String {
    at.split_once('T').and_then(|(_, time)| time.get(..5)).unwrap_or_default().to_string()
}

/// With a large letter, where it begins a line.
fn begins(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

impl Page<'_> {
    // ── What the code says, in the app's language ────────────────────────

    /// A role that ships by its name in the app's language; one the person or the super agent made, as they called it.
    fn role(&self, name: &str) -> String {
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
    fn off(&self, nudge: &Nudge) -> String {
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
    fn why(&self, quest: &Quest, why: &str) -> String {
        quest.nudges.iter().rfind(|nudge| nudge.fact == why).map_or(why.to_string(), |nudge| self.off(nudge))
    }

    /// How a turn ended, or what was done about a sign.
    fn how(&self, words: &str) -> String {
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
    fn did(&self, nudge: &Nudge) -> String {
        let told = nudge.did.strip_prefix(&How::Told.with(&nudge.fact)).map(|rest| How::Told.with(rest.trim_start()));
        self.how(told.as_deref().unwrap_or(&nudge.did))
    }

    // ── What needs the person ────────────────────────────────────────────

    /// What each quest asks: one of them whole, each other one in a line.
    fn questions(&self, going: &[Quest]) -> Vec<Record> {
        let asks: Vec<(&Quest, Vec<(String, String)>)> = going.iter().filter_map(|quest| Some((quest, self.needs(quest)?))).collect();
        let is_there = |name: &str| asks.iter().any(|(quest, _)| quest.name == name);
        let whole = match (&self.by.opened.quest, self.by.held) {
            (Some(open), _) => Some(open.as_str()),
            // (While the person writes, none comes that was not there.)
            (None, Some(held)) => Some(held),
            (None, None) => asks.first().map(|(quest, _)| quest.name.as_str()),
        };
        let whole = whole.filter(|name| is_there(name)).map(str::to_string);
        let record = |(quest, values): (&Quest, Vec<(String, String)>)| {
            let is_whole = whole.as_ref() == Some(&quest.name);
            let of = |name: &str| values.iter().find(|(known, _)| known == name).map(|(_, words)| words.clone());
            let line = || some([("quest", Some(quest.name.clone())), ("line", of("title")), ("line-asks", Some([of("asks"), of("thing")].into_iter().flatten().collect::<Vec<_>>().join(" ").replace('\n', " ")))]);
            Record { id: quest.name.clone(), values: if is_whole { values } else { line() } }
        };
        asks.into_iter().map(record).collect()
    }

    /// The question of this quest that waits longest, or why it could not go on.
    fn needs(&self, quest: &Quest) -> Option<Vec<(String, String)>> {
        let wrong = quest.stopped.as_ref().filter(|why| !why.is_empty()).map(|why| self.went_wrong(quest, why));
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

    fn is_open(&self, quest: &Quest) -> bool {
        self.by.opened.quest.as_ref() == Some(&quest.name)
    }

    fn went_wrong(&self, quest: &Quest, why: &str) -> Vec<(String, String)> {
        some([
            ("quest", Some(quest.name.clone())),
            ("title", Some(title(quest))),
            ("asks", Some(self.say.fill(word::QUESTS_WRONG, &[("why", why)]))),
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
        let asks = self.asks(question, item.as_deref());
        let why = match &question.thing {
            Some(_) => item.as_ref().map_or(say.say(word::QUESTS_NEEDS_IT_ALL).to_string(), |_| about(word::QUESTS_NEEDS_IT)),
            None => self.why(quest, &question.why),
        };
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
        let leads: Vec<String> = (0..question.answers.len()).map(line).chain((question.advises < question.answers.len()).then(|| say.fill(word::QUESTS_ADVISED, &[("answer", &words(question.advises))]))).collect();
        let meanwhile = self.goes_on_beside(quest, question).or_else(|| question.meanwhile.clone()).map_or(say.say(word::QUESTS_MEANWHILE_NOTHING).to_string(), |item| say.fill(word::QUESTS_MEANWHILE, &[("item", &item)]));
        let mut values = some([
            ("quest", Some(quest.name.clone())),
            ("title", Some(title(quest))),
            ("asks", Some(asks)),
            ("thing", question.thing.as_ref().map(|thing| thing.shown.clone())),
            ("question", Some((n + 1).to_string())),
            ("why-title", Some(say.say(word::QUESTS_WHY).into())),
            ("why", Some(why)),
            ("leads", Some(leads.join("\n"))),
            ("meanwhile", Some(meanwhile)),
        ]);
        values.extend((0..question.answers.len()).map(|at| (format!("{}-{}", if at == question.advises { "advised" } else { "answer" }, at + 1), words(at))));
        values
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

    fn count(&self, count: usize, one: Word, many: Word) -> String {
        if count == 1 { self.say.say(one).to_string() } else { self.say.fill(many, &[("count", &count.to_string())]) }
    }

    /// `3 are open · 1 is at work now · nothing is off`.
    fn stand(&self, loops: &[Loop]) -> String {
        let say = |word: Word| self.say.say(word).to_string();
        let (at_work, off) = (loops.iter().filter(|one| one.is_at_work()).count(), loops.iter().filter(|one| one.off.is_some()).count());
        let off = if off == 0 { say(word::QUESTS_OFF_NONE) } else { self.count(off, word::QUESTS_OFF_ONE, word::QUESTS_OFF_MANY) };
        let at_work = if at_work == 0 { say(word::QUESTS_AT_WORK_NONE) } else { self.count(at_work, word::QUESTS_AT_WORK_ONE, word::QUESTS_AT_WORK_MANY) };
        let now = match self.by.now.as_of().filter(|_| self.by.place == Place::Elsewhere) {
            _ if !self.by.now.is_known() => say(word::QUESTS_NOT_KNOWN),
            Some(time) => format!("{} {at_work}", self.say.fill(word::QUESTS_AS_OF, &[("time", &time)])),
            None => at_work,
        };
        [self.count(loops.len(), word::QUESTS_OPEN_ONE, word::QUESTS_OPEN_MANY), now, off].join(" · ")
    }

    fn looped<'a>(&'a self, quest: &'a Quest) -> Loop<'a> {
        let whole = Whole::listed(self.files, &quest.name).ok();
        let turns: Vec<&Turn> = quest.turns.iter().filter(|turn| turn.ended.is_none() && quest.stopped.is_none()).collect();
        let measures = |job: &Job| job.ready().into_iter().find(|next| matches!(next, Next::Measure(_))).map(|next| (job.name.clone(), next.item()));
        let measured = whole.iter().flat_map(|whole| &whole.jobs).rfind(|job| job.summary.is_none()).filter(|_| turns.is_empty() && quest.stopped.is_none()).and_then(measures);
        let now = self.by.now.of(&quest.name).filter(|_| !turns.is_empty() || measured.is_some());
        // Something was off with an item that is worked on, and it is not known to be over.
        let is_of = |nudge: &&Nudge| turns.iter().any(|turn| (&turn.job, turn.item) == (&nudge.job, nudge.item)) && nudge.helped != Some(true);
        let off = quest.nudges.iter().rfind(is_of);
        let turn = turns.last().copied();
        let mut one = Loop { quest, whole, turns, now, measured, off, values: Vec::new() };
        let (doing, state) = self.stands(&one);
        let waits = now.and_then(|now| now.at.values().find_map(|doing| doing.waits.clone()));
        let in_turn = || now.and_then(|now| now.in_turn).map(|why| self.in_turn(why));
        one.values = some([
            ("quest", Some(quest.name.clone())),
            ("name", Some(title(quest))),
            ("doing", Some(doing)),
            ("state", Some(state.into())),
            ("steps", Some([self.steps(&one), self.listed(&one).iter().find_map(|(job, n, item)| self.bars(&one, job, *n, item)).unwrap_or_default()].join("\n").trim_end().to_string())),
            ("rounds", self.listed(&one).iter().find_map(|(.., item)| self.rounds(item))),
            ("off", off.map(|_| "again".into())),
            ("off-why", off.map(|nudge| self.off(nudge))),
            ("note", waits.or_else(|| turn?.instead.clone().or_else(|| one.turns.iter().find_map(|turn| self.long(quest, turn)))).or_else(in_turn)),
        ]);
        one
    }

    /// That the one who works now has gone on for long with nothing handed in. No number of steps ends work,
    /// so the person is told, and it is theirs to stop.
    fn long(&self, quest: &Quest, turn: &Turn) -> Option<String> {
        // The fact of each begins with how many calls were made since the one before.
        let calls = |nudge: &Nudge| nudge.fact.split(' ').next()?.parse::<usize>().ok();
        let looks: Vec<usize> = quest.nudges.iter().filter(|nudge| nudge.chat == turn.chat && nudge.sign == Sign::NothingMoves).filter_map(calls).collect();
        (looks.len() >= LONG).then(|| self.say.fill(word::QUESTS_LONG, &[("calls", &looks.iter().sum::<usize>().to_string())]))
    }

    /// Why what could be made side by side is made one after another.
    fn in_turn(&self, why: InTurn) -> String {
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

    fn minutes(&self, since: &str) -> Option<u32> {
        seconds_since(since).map(|seconds| seconds / 60).filter(|minutes| *minutes > 0)
    }

    /// Who has it, in which round, and for how long.
    fn who(&self, one: &Loop, turn: &Turn) -> String {
        let item = one.whole.as_ref().and_then(|whole| whole.of(&turn.job, turn.item));
        let round = item.and_then(|item| item.rounds.as_ref()).filter(|_| !turn.is_trying).map(|rounds| self.round(rounds.each.len()));
        let who = match (turn.item, turn.job.is_empty()) {
            (0, true) => self.say.say(word::QUESTS_BEGINS).to_string(),
            (0, false) => self.say.say(word::QUESTS_DECIDES).to_string(),
            _ => self.say.fill(if turn.is_trying { word::QUESTS_TRIES_IT } else { word::QUESTS_MAKES }, &[("who", &self.role(&turn.role))]),
        };
        let long = self.minutes(&turn.began).map(|minutes| self.say.fill(word::QUESTS_MINUTES, &[("minutes", &minutes.to_string())]));
        [round, Some(who), long].into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }

    /// Who does what in it, and how it stands. Only one who is at work is shown so.
    fn stands(&self, one: &Loop) -> (String, &'static str) {
        let quest = one.quest;
        let say = |word: Word| self.say.say(word).to_string();
        let numbers = one.whole.as_ref().map(Whole::numbers).unwrap_or_default();
        let how_far = (numbers.items > 1).then(|| self.say.fill(word::QUESTS_OF, &[("done", &(numbers.done + numbers.not_tried).to_string()), ("items", &numbers.items.to_string())]));
        let asks = quest.questions.iter().find(|question| question.is_open());
        let rest = (self.by.rests)(&quest.name);
        // (One of them is enough to say what all wait for: with one at work, it goes on.)
        let is_at_work = one.is_at_work();
        let waits_for_model = !is_at_work && one.turns.iter().filter_map(|turn| one.does(turn)).any(|now| now.moment.does == Runs::WaitsForModel);
        let makers = one.turns.iter().filter(|turn| turn.item > 0).count();
        let who = || if makers > 1 { Some(self.say.fill(word::QUESTS_SIDE_BY_SIDE, &[("count", &makers.to_string())])) } else { one.turns.last().map(|turn| self.who(one, turn)) };
        let (now, state) = match &quest.stopped {
            Some(why) if !why.is_empty() => (say(word::QUESTS_WAITS), "failed"),
            Some(_) if rest.is_none() && self.by.place != Place::Elsewhere && quest.turn().is_some() => (say(word::QUESTS_STOPPING), "waiting"),
            Some(_) => (say(word::QUESTS_STOPPED), "waiting"),
            None if !is_at_work && asks.is_some_and(|question| question.thing.is_some()) => (say(word::QUESTS_WAITS), "needs-you"),
            None if rest == Some(Rest::InUse) => (say(word::QUESTS_WAITS_FOLDER), "waiting"),
            None if waits_for_model => (format!("{} · {}", say(word::QUESTS_WAITS_MODEL), who().unwrap_or_default()), "waiting"),
            None if !one.turns.is_empty() => (who().unwrap_or_default(), if is_at_work { "working" } else { "waiting" }),
            None if asks.is_some() => (say(word::QUESTS_WAITS), "needs-you"),
            None if one.measured.is_some() => (say(word::QUESTS_IS_MEASURED), if is_at_work { "working" } else { "waiting" }),
            None if quest.turns.is_empty() => (say(word::QUESTS_BEGINS), "waiting"),
            None => (say(word::QUESTS_RESTS), "waiting"),
        };
        (how_far.into_iter().chain([now]).collect::<Vec<_>>().join(" · "), state)
    }

    /// The job that goes on, else the last there was: its items, each of what one was split into in its place.
    fn listed<'b>(&self, one: &'b Loop) -> Vec<(&'b Job, usize, &'b Item)> {
        let jobs = one.whole.iter().flat_map(|whole| &whole.jobs);
        let job = jobs.clone().rfind(|job| job.summary.is_none()).or_else(|| jobs.clone().next_back());
        job.into_iter().flat_map(|job| job.numbered().map(move |(n, item)| (job, n, item))).filter(|(.., item)| item.parts().is_empty()).collect()
    }

    fn sign(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> &'static str {
        let turn = one.turn(job, n);
        let is_at_work = turn.is_some_and(|turn| one.is_at(turn)) || one.is_measured(job, n) && one.is_measuring();
        match item.state {
            State::Done { .. } => "good",
            State::NotTried { .. } => "untried",
            State::Stuck { .. } => "stuck",
            State::Left { .. } => "left",
            _ if turn.is_some() || one.is_measured(job, n) => if is_at_work { "now" } else { "waits" },
            _ if item.why_again().is_some() || !item.doubts.is_empty() => "again",
            _ => "next",
        }
    }

    /// Which of these stand beside each other: those of which none needs another, where one of them has a copy, or had.
    fn forks(&self, items: &[(&Job, usize, &Item)]) -> Vec<Fork> {
        let mut forks = vec![Fork::None; items.len()];
        let mut from = 0;
        while from < items.len() {
            let is_apart = |at: usize| (from..at).all(|other| items[at].0.are_apart(items[at].1, items[other].1));
            let to = (from + 1..items.len()).find(|at| !is_apart(*at)).unwrap_or(items.len());
            if to - from > 1 && items[from..to].iter().any(|(.., item)| item.part.is_some()) {
                (from..to).for_each(|at| forks[at] = if items[at].2.is_apart() { Fork::Copy } else { Fork::Beside });
            }
            from = to;
        }
        forks
    }

    /// Its flow: of one item, that it is made, tried, and as was said; of several, each of them.
    fn steps(&self, one: &Loop) -> String {
        let say = |word: Word| self.say.say(word);
        let items = self.listed(one);
        let [(job, n, item)] = items[..] else {
            let line = |((job, n, item), fork): (&(&Job, usize, &Item), Fork)| {
                let who = one.turn(job, *n).filter(|_| fork != Fork::None).map(|turn| format!("\t{}", self.who(one, turn)));
                format!("{}{}: {}{}", self.sign(one, job, *n, item), fork.word(), item.what.replace(['\n', '\t'], " "), who.unwrap_or_default())
            };
            return items.iter().zip(self.forks(&items)).map(line).collect::<Vec<_>>().join("\n");
        };
        let sign = self.sign(one, job, n, item);
        let is_tried = one.turn(job, n).is_some_and(|turn| turn.is_trying);
        let is_made = is_tried || matches!(item.state, State::ToBeTried { .. } | State::Done { .. } | State::NotTried { .. });
        let made = match sign {
            _ if is_made => ("good", word::QUESTS_MADE_STEP),
            "now" | "waits" if item.why_again().is_some() => (sign, word::QUESTS_MADE_AGAIN),
            "now" | "waits" => (sign, word::QUESTS_IS_MADE),
            _ => (sign, word::QUESTS_MADE_STEP),
        };
        let tried = match sign {
            "untried" => (sign, word::QUESTS_NOT_TRIED),
            "left" => (sign, word::QUESTS_TRIED),
            "good" => (sign, word::QUESTS_TRIED),
            "now" | "waits" if is_tried => (sign, word::QUESTS_IS_TRIED),
            _ => ("next", word::QUESTS_TRIED),
        };
        let as_said = (if sign == "good" { "good" } else { "next" }, word::QUESTS_AS_SAID);
        [made, tried, as_said].map(|(sign, word)| format!("{sign}: {}", say(word))).join("\n")
    }

    // ── Its rounds ───────────────────────────────────────────────────────

    fn round(&self, round: usize) -> String {
        if round == 0 { self.say.say(word::QUESTS_BEFORE).to_string() } else { self.say.fill(word::QUESTS_IN_ROUND, &[("round", &round.to_string())]) }
    }

    /// How far its number is: `ms for 1000 orders: 690 at best, 1480 before, 500 wanted`.
    fn rounds(&self, item: &Item) -> Option<String> {
        let rounds = item.rounds.as_ref()?;
        let (best, before) = (rounds.number_of(rounds.best())?, rounds.number_of(0)?);
        let said = self.say.fill(word::QUESTS_ROUNDS, &[("number", &rounds.number), ("best", &number(best)), ("before", &number(before))]);
        Some(match rounds.wanted {
            Some(wanted) => self.say.fill(word::QUESTS_ROUNDS_WANTED, &[("rounds", &said), ("wanted", &number(wanted))]),
            None => said,
        })
    }

    /// A line for each bar: how it was before, the best, and the last of the others; each is called by its number.
    fn bars(&self, one: &Loop, job: &Job, n: usize, item: &Item) -> Option<String> {
        let rounds = item.rounds.as_ref().filter(|rounds| !rounds.each.is_empty())?;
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
            format!("{sign}: {}: {called}", round.number().map(number).unwrap_or_default())
        };
        let mut lines: Vec<String> = rounds.each.iter().enumerate().filter(|(at, _)| *at == 0 || *at == rounds.best() || *at >= last).map(bar).collect();
        if one.is_measured(job, n) || one.turn(job, n).is_some_and(|turn| !turn.is_trying) {
            lines.push(format!("going: : {}", rounds.each.len()));
        }
        lines.extend(rounds.wanted.map(|wanted| format!("wanted: {}:", number(wanted))));
        Some(lines.join("\n"))
    }

    // ── The open one ─────────────────────────────────────────────────────

    fn opened(&self, one: &Loop) -> Record {
        let quest = one.quest;
        let say = |word: Word| Some(self.say.say(word).to_string());
        let is_stopped = quest.stopped.is_some();
        let is_here = self.by.place != Place::Elsewhere;
        let given = self.minutes(&quest.began).map(|minutes| self.say.fill(word::QUESTS_GIVEN, &[("minutes", &minutes.to_string())]));
        let mut values: Vec<(String, String)> = one.values.iter().filter(|(name, _)| !name.starts_with("off") && name != "steps" && name != "rounds").cloned().collect();
        if let (Some((_, doing)), Some(given)) = (values.iter_mut().find(|(name, _)| name == "doing"), given) {
            *doing = format!("{doing} · {given}");
        }
        // Of one item the steps stand there; of several each has its own sign.
        let steps = (self.listed(one).len() == 1).then(|| self.steps(one));
        values.extend(some([
            ("steps", steps),
            ("wants", Some(format!("“{}”", quest.wants))),
            ("never", (!quest.never.is_empty()).then(|| self.say.fill(word::QUESTS_NEVER, &[("what", &quest.never.join(" · "))]))),
            ("stop", say(word::QUESTS_STOP).filter(|_| !is_stopped && is_here)),
            ("go-on", say(word::QUESTS_GO_ON).filter(|_| is_stopped && is_here)),
            ("forget", say(word::QUESTS_FORGET).filter(|_| is_stopped && is_here)),
            ("close", say(word::QUESTS_CLOSE)),
            ("say", say(word::QUESTS_SAY_MORE).filter(|_| is_here)),
            ("tell", say(word::QUESTS_TELL)),
        ]));
        Record { id: quest.name.clone(), values }
    }

    /// Each of these items of the open one, with all that is kept of it.
    fn items(&self, one: &Loop, items: Vec<(&Job, usize, &Item)>) -> Vec<Record> {
        let kept: Vec<Part> = Whole::read(self.files, &one.quest.name).map(|whole| whole.deep_dive()).unwrap_or_default();
        let forks = self.forks(&items);
        let record = |(at, (job, n, item)): (usize, &(&Job, usize, &Item))| {
            let name = quest::name_of(&job.name, *n);
            let turn = one.turn(job, *n);
            let off = one.off.filter(|nudge| turn.is_some() && (&nudge.job, nudge.item) == (&job.name, *n));
            let is_measured = one.is_measured(job, *n);
            let seen = match &item.state {
                State::Done { by, saw, .. } if by == chat::job::ITSELF => Some(self.say.fill(word::QUESTS_SEEN_ITSELF, &[("saw", &short(saw, SAID))])),
                State::Done { by, saw, .. } => Some(self.say.fill(word::QUESTS_SEEN, &[("who", &self.role(by)), ("saw", &short(saw, SAID))])),
                State::NotTried { why, .. } | State::Stuck { why } => Some(short(&self.why(one.quest, why), SAID)),
                State::Left { why } => Some(self.say.fill(word::QUESTS_LEFT_OUT, &[("why", &short(why, SAID))])),
                // (That it was let go of in the middle is no fault that somebody found.)
                _ => item.why_again().map(|why| match why {
                    Why::SentBack(why) => self.say.fill(word::QUESTS_SENT_BACK, &[("what", why)]),
                    Why::Found(what) => self.say.fill(word::QUESTS_FOUND, &[("what", &short(what, SAID))]),
                }).or_else(|| item.was_begun().then(|| self.say.say(word::QUESTS_GOES_ON_FROM).to_string())),
            };
            let does = turn.and_then(|turn| one.does(turn)).or_else(|| one.now.filter(|_| is_measured)?.at.get(&key(&job.name, *n)));
            let last = does.map(|now| match (&now.moment.does, &now.moment.last) {
                (Runs::Runs(call), _) => self.say.fill(word::QUESTS_RUNS, &[("call", call)]),
                (_, Some(last)) => last.clone(),
                _ => self.say.say(word::QUESTS_NONE_YET).to_string(),
            });
            let all = kept.iter().find(|part| part.item.as_ref().is_some_and(|(known, _)| *known == name)).map(|part| part.words.trim_start_matches("- ").replace("\n- ", "\n"));
            // One that is made can be sent back. (What is still to be made has every word said to all of it.)
            let is_made = matches!(item.state, State::ToBeTried { .. } | State::Done { .. } | State::NotTried { .. } | State::Stuck { .. }) && job.is_measured_by(*n).is_ok();
            let back = |word: Word| (is_made && self.by.place != Place::Elsewhere).then(|| self.say.say(word).to_string());
            let values = some([
                ("sign", Some(format!("{}{}", self.sign(one, job, *n, item), forks[at].word()))),
                ("on", (at + 1 < items.len()).then(|| "on".into())),
                ("title", Some(item.what.clone())),
                ("who", Some([Some(name.clone()), (forks[at] == Fork::Copy).then(|| self.say.say(word::QUESTS_OWN_COPY).to_string()), turn.map(|turn| self.who(one, turn)), is_measured.then(|| self.say.say(word::QUESTS_IS_MEASURED).to_string())].into_iter().flatten().collect::<Vec<_>>().join(" · "))),
                ("done-when", Some(self.done_when(job, *n, item))),
                ("helper", self.helpers(job, item)),
                ("rounds", self.rounds(item)),
                ("bars", self.bars(one, job, *n, item)),
                ("quest", Some(one.quest.name.clone())),
                ("item", Some(name.clone())),
                ("send-back", back(word::QUESTS_SEND_BACK)),
                ("send-back-say", back(word::QUESTS_SEND_BACK_SAY)),
                ("seen", seen),
                ("last", last),
                ("off", off.map(|_| "again".into())),
                ("off-why", off.map(|nudge| self.off(nudge))),
                ("off-did", off.map(|nudge| begins(&self.did(nudge)))),
                ("all-title", all.as_ref().map(|_| self.say.say(word::QUESTS_ALL_OF_IT).to_string())),
                ("all", all),
            ]);
            // (By its quest too: what is typed at `1.1` of one is not said to `1.1` of another.)
            Record { id: format!("{}/{name}", one.quest.name), values }
        };
        items.iter().enumerate().map(record).collect()
    }

    /// When it is done, as it was written at first, and what the person said since, which counts first.
    fn done_when(&self, job: &Job, n: usize, item: &Item) -> String {
        let when = self.say.fill(word::QUESTS_DONE_WHEN, &[("when", &item.done_when)]);
        let since = job.said_since(n).join(" ");
        if since.is_empty() { when } else { format!("{when}\n{}", self.say.fill(word::QUESTS_SINCE, &[("what", &since)])) }
    }

    /// Who of those that have this item was made for this quest alone, of what role, and what it was told.
    fn helpers(&self, job: &Job, item: &Item) -> Option<String> {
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
    fn said_since<'a>(&self, one: &'a Loop) -> Vec<(&'a str, &'static str, String, String)> {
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
    fn measured<'a>(&self, one: &'a Loop) -> Vec<(&'a str, &'static str, String, String)> {
        let items = one.whole.iter().flat_map(|whole| &whole.jobs).flat_map(|job| &job.items);
        let line = |item: &'a Item, at: usize, round: &'a Round| {
            let (sign, came) = match &round.came {
                // (A tick is for what another found right.)
                Came::Kept if at == 0 => ("next", String::new()),
                Came::Kept => ("next", self.say.say(word::QUESTS_KEPT).to_string()),
                Came::NotBetter => ("next", self.say.say(word::QUESTS_NOT_BETTER).to_string()),
                Came::PutAside(why) | Came::Wrong(why) => ("again", self.say.fill(word::QUESTS_PUT_ASIDE, &[("why", &short(why, SAID))])),
            };
            let number = round.number().map(number);
            let with = [("item", item.what.as_str()), ("round", &self.round(at)), ("number", number.as_deref().unwrap_or_default())];
            let said = self.say.fill(if number.is_some() { word::QUESTS_WENT_MEASURED } else { word::QUESTS_WENT_NO_NUMBER }, &with[..if number.is_some() { 3 } else { 2 }]);
            (round.at.as_str(), sign, said, [short(&round.did, SAID), came].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · "))
        };
        items.filter_map(|item| Some((item, item.rounds.as_ref()?))).flat_map(|(item, rounds)| rounds.each.iter().enumerate().map(move |(at, round)| line(item, at, round))).collect()
    }

    /// What was made in a copy and is in the folder now.
    fn joined<'a>(&self, one: &'a Loop) -> Vec<(&'a str, &'static str, String, String)> {
        let items = one.whole.iter().flat_map(|whole| &whole.jobs).flat_map(|job| &job.items);
        let line = |item: &'a Item| {
            let join = item.part.as_ref().filter(|part| part.is_joined)?.join.as_ref()?;
            let files = short(&join.files.join(", "), SAID);
            let how = if join.is_beside { self.say.fill(word::QUESTS_WENT_BESIDE, &[("files", &files)]) } else { files };
            Some((join.at.as_str(), "good", self.say.fill(word::QUESTS_WENT_JOINED, &[("item", &item.what)]), how))
        };
        items.filter_map(line).collect()
    }

    /// What happened in it, the last first.
    fn went(&self, one: &Loop) -> Vec<Record> {
        let quest = one.quest;
        let what = |job: &str, n: usize| one.whole.as_ref().and_then(|whole| whole.of(job, n)).map(|item| item.what.clone()).unwrap_or_default();
        let about = |word: Word, job: &str, n: usize| self.say.fill(word, &[("item", &what(job, n))]);
        let mut went: Vec<(&str, &str, String, String)> = vec![(&quest.began, "said", self.say.say(word::QUESTS_WENT_GIVEN).to_string(), String::new())];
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
        let before = went.len().saturating_sub(WENT);
        let (last, count) = (went.len() - before, went.len());
        let mut records: Vec<Record> = went.into_iter().enumerate().rev().take(WENT).enumerate().map(|(at, (n, (when, sign, what, how)))| {
            let how = [time(when), how].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · ");
            let values = some([
                ("heading", (at == 0).then(|| self.say.say(word::QUESTS_WENT).to_string())),
                ("sign", Some(sign.into())),
                ("on", (at + 1 < last || before > 0).then(|| "on".into())),
                ("what", Some(what)),
                ("how", Some(how)),
            ]);
            Record { id: format!("{n}"), values }
        }).collect();
        if before > 0 {
            records.push(Record { id: format!("before-{count}"), values: some([("sign", Some("next".into())), ("what", Some(self.say.fill(word::QUESTS_WENT_BEFORE, &[("count", &before.to_string())])))]) });
        }
        records
    }

    // ── What is done ─────────────────────────────────────────────────────

    fn done(&self, quest: &Quest) -> Record {
        let whole = Whole::listed(self.files, &quest.name).ok();
        let numbers = whole.as_ref().map(Whole::numbers).unwrap_or_default();
        let seen = (numbers.items > 0).then(|| {
            let sign = if numbers.done == numbers.items { "good" } else { "untried" };
            format!("{sign}: {}", self.say.fill(word::QUESTS_SEEN_OF, &[("done", &numbers.done.to_string()), ("items", &numbers.items.to_string())]))
        });
        let values = some([("quest", Some(quest.name.clone())), ("name", Some(title(quest))), ("nutshell", whole.map(|whole| alone(&whole.nutshell()))), ("seen", seen)]);
        Record { id: quest.name.clone(), values }
    }

    /// The open one, where it is done: its buttons say how deep it is told.
    fn opened_done(&self, quest: &Quest) -> Record {
        let say = |word: Word| Some(self.say.say(word).to_string());
        let depth = self.by.opened.depth;
        let button = |is_shown: bool, of: Depth, word: Word| say(word).filter(|_| is_shown == (of == depth));
        let values = some([
            ("quest", Some(quest.name.clone())),
            ("name", Some(title(quest))),
            ("state", Some("ended".into())),
            ("wants", Some(format!("“{}”", quest.wants))),
            ("nutshell-shown", button(true, Depth::Nutshell, word::QUESTS_NUTSHELL)),
            ("nutshell", button(false, Depth::Nutshell, word::QUESTS_NUTSHELL)),
            ("dive-shown", button(true, Depth::Dive, word::QUESTS_DIVE)),
            ("dive", button(false, Depth::Dive, word::QUESTS_DIVE)),
            ("deep-shown", button(true, Depth::DeepDive, word::QUESTS_DEEP_DIVE)),
            ("deep", button(false, Depth::DeepDive, word::QUESTS_DEEP_DIVE)),
            ("forget", say(word::QUESTS_FORGET).filter(|_| self.by.place != Place::Elsewhere)),
            ("close", say(word::QUESTS_CLOSE)),
            ("say", say(word::QUESTS_SAY_MORE).filter(|_| self.by.place != Place::Elsewhere)),
            ("tell", say(word::QUESTS_TELL)),
        ]);
        Record { id: quest.name.clone(), values }
    }

    /// What is told of it, as deep as was asked.
    fn told(&self, quest: &Quest) -> Vec<Record> {
        let Ok(whole) = Whole::read(self.files, &quest.name) else { return Vec::new() };
        let depth = self.by.opened.depth;
        // (Each item stands under it, with all that is kept of it.)
        let parts = depth.parts(&whole).into_iter().filter(|part| part.item.is_none());
        parts.map(|part| self.part(&whole, &part)).enumerate().map(|(at, values)| Record { id: format!("{}/{at}", quest.name), values }).collect()
    }

    fn part(&self, whole: &Whole, part: &Part) -> Vec<(String, String)> {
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

    fn counted(&self, whole: &Whole) -> String {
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
