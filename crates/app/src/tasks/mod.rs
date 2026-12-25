//! tasks: the canvas, for whoever works on something and tells what it does in one plain form. Nothing here knows who
//! that is: the super agent is one (`quests/shown.rs` fills the form), and another needs no change of this.
//!
//! ```text
//!   whoever works ─► Told: its tasks, their parts, who is at each and how it stands ─► Shown: the page's records
//!                                                                                         │
//!                                    ui/pages/super-agent.md ─► map.rs, signs.rs draw them ◄┘
//! ```
//!
//! | file | what |
//! |---|---|
//! | `tasks/map.rs` | where each stands, the lines between them, and what is open beside them |
//! | `tasks/signs.rs` | the signs of who works on one, and its bars |

pub mod map;
pub mod signs;

use dry_core::Record;
use dry_core::ui::{Data, Language, Word, word};
use serde_json::{Value, json};

use crate::store::Store;

/// The document the page's own view is kept as: which task is open, how deep, and whether all that is done is listed.
const VIEW: &str = "quests";
/// How many of those that are done are listed before the rest is asked for.
const LAST_DONE: usize = 8;
/// From so many on each has a small place: its signs in one line, and no parts of its own on the map.
const MANY: usize = 7;
/// What whoever leads them is opened by: no task has a name with a space in it.
pub const LEAD: &str = "the super agent";
/// What the person says goes back to it: no sign of somebody who works.
pub const SAID_BACK: &str = "said back";

// ── What is told ─────────────────────────────────────────────────────────

/// All that whoever works on tasks tells of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// Those that are not done, in the order they were given.
    pub tasks: Vec<Task>,
    /// What needs the person, by its task (`ui/objects/quest-questions.md`); the one that waits longest first.
    pub questions: Vec<Record>,
    /// Those that are done (`ui/objects/loops-done.md`), the last first, and how many there are in all.
    pub done: Vec<Record>,
    pub every_done: usize,
    pub place: Place,
    pub known: Known,
    /// What is open beside the map.
    pub open: Open,
}

/// One that is not done: all of it, and its parts where it has several.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub whole: Part,
    pub parts: Vec<Part>,
    /// The person stopped it, or it stopped since it went wrong.
    pub is_stopped: bool,
    pub went: Went,
}

/// Something that somebody is at: a task, or a part of one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub id: String,
    pub name: String,
    /// How it stands, in a few words.
    pub stands: String,
    pub is_at_work: bool,
    pub needs: bool,
    /// Who is at it, one after another. Of a whole task the last is whoever leads.
    pub steps: Vec<Step>,
    /// Why it is made once more.
    pub why: Option<String>,
    /// What each round of it came to, where it is measured.
    pub bars: Vec<Bar>,
    /// What is to be seen of it at this moment; and nothing was heard for long.
    pub says: Option<String>,
    pub is_quiet: bool,
}

/// Who is at it, by the sign of how they stand (`signs::meaning`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub sign: &'static str,
    pub who: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub sign: &'static str,
    pub number: String,
    pub called: String,
}

/// What is off with a task, the most pressing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Went {
    #[default]
    Well,
    /// Something was seen that does not get on.
    Off,
    /// Whoever tried it found it wrong.
    Wrong,
    /// The person sent it back.
    Back,
}

/// Of when what goes on is known.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Known {
    #[default]
    Now,
    AsOf(String),
    Not,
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

/// The records of what is open; none: nothing is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub opened: Vec<Record>,
    /// What it asks the person.
    pub asks: Vec<Record>,
    /// Each time it was made, where that was more than once; who made and tried it then; the two sides; and the pages.
    pub tries: Vec<Record>,
    pub who: Vec<Record>,
    pub sides: Vec<Record>,
    pub tabs: Vec<Record>,
    pub lines: Vec<Record>,
}

// ── What the person looks at ─────────────────────────────────────────────

/// How near what is open is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Short,
    Details,
}

impl Side {
    pub fn named(name: &str) -> Result<Side, String> {
        match name.trim() {
            "short" => Ok(Side::Short),
            "details" => Ok(Side::Details),
            other => Err(format!("{other}: say short or details")),
        }
    }

    pub fn name(self) -> &'static str {
        if self == Side::Short { "short" } else { "details" }
    }
}

/// What the page has open: a task, or one item of it (`1.2`); and of its details the page, whose turn, and which step.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub quest: Option<String>,
    pub item: Option<String>,
    pub side: Side,
    pub page: Option<String>,
    /// The turn, by its number in the task's record.
    pub turn: Option<usize>,
    pub step: Option<usize>,
    /// What is cut where it is long is there whole.
    pub whole: bool,
    /// All that is done is listed.
    pub all: bool,
}

impl Opened {
    /// (The side is one of the person's own preferences: it is there for whatever is opened next.)
    pub fn read(store: &dyn Store) -> Opened {
        let kept = store.read(VIEW).map(|found| found.tree).unwrap_or_default();
        let word = |name: &str| kept["opened"][name].as_str().filter(|word| !word.is_empty()).map(str::to_string);
        let number = |name: &str| word(name).and_then(|word| word.parse().ok());
        let side = crate::state::read_or_new::<dry_core::Preferences>(store, crate::state::PREFERENCES).view.side;
        Opened {
            quest: word("quest"),
            item: word("item"),
            side: side.and_then(|side| Side::named(&side).ok()).unwrap_or_default(),
            page: word("page"),
            turn: number("turn"),
            step: number("step"),
            whole: word("whole").as_deref() == Some("yes"),
            all: word("all").as_deref() == Some("yes"),
        }
    }

    /// How many of those that are done are listed.
    pub fn most_done(&self) -> usize {
        if self.all { usize::MAX } else { LAST_DONE }
    }

    pub fn keep(&self, store: &dyn Store) -> Result<(), String> {
        let number = |number: Option<usize>| number.map(|number| number.to_string()).unwrap_or_default();
        let said = |is: bool| if is { "yes" } else { "no" };
        let opened = json!({ "quest": self.quest.as_deref().unwrap_or_default(), "item": self.item.as_deref().unwrap_or_default(), "page": self.page.as_deref().unwrap_or_default(), "turn": number(self.turn), "step": number(self.step), "whole": said(self.whole), "all": said(self.all) });
        store.write(VIEW, None, &json!({ "opened": opened }), &Value::Null)?;
        let mut preferences: dry_core::Preferences = crate::state::changeable(crate::state::read_or_new(store, crate::state::PREFERENCES))?;
        if preferences.view.side.as_deref().unwrap_or("short") == self.side.name() {
            return Ok(());
        }
        preferences.view.side = Some(self.side.name().to_string());
        crate::state::write(store, crate::state::PREFERENCES, None, &preferences)
    }
}

// ── What the page shows ──────────────────────────────────────────────────

/// The records of the page's objects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// How many go on, whether or not they need the person: neither done nor stopped.
    pub run: usize,
    /// Those that were stopped, by their names: they wait for nothing but the person's word to go on.
    pub stopped: Vec<String>,
    pub said: Vec<(String, String)>,
    pub questions: Vec<Record>,
    /// Whose question stands on top of the map.
    pub asked: Option<String>,
    pub going: Vec<Record>,
    pub done: Vec<Record>,
    pub open: Open,
}

/// How many quests need the person, by the records of the page.
pub fn need_you(data: &Data) -> usize {
    crate::running::whole_tasks(data.records("loops-going")).filter(|place| &*place.words("state") == "needs-you").count()
}

impl Shown {
    /// Only their places, which is what the list on every page is made of.
    pub fn listed(tasks: &[Task], opened: &Opened, say: &'static Language) -> Shown {
        Shown { stopped: stopped(tasks), going: places(tasks, opened, say), ..Shown::default() }
    }

    /// `held`: the question that stands there whole while the person writes; no other takes its place then.
    pub fn of(told: Told, opened: &Opened, held: Option<&str>, say: &'static Language) -> Shown {
        let Told { tasks, questions, done, every_done, place, known, open } = told;
        let is_none = tasks.is_empty() && every_done == 0;
        let one = |word: Word, is_there: bool| is_there.then(|| say.say(word).to_string());
        let note = match place {
            // (With nothing given yet, the card above says it.)
            Place::NoModel if !tasks.is_empty() => Some(word::QUESTS_NO_MODEL),
            Place::Elsewhere if !tasks.is_empty() => Some(word::QUESTS_ELSEWHERE),
            Place::WhileOpen if !tasks.is_empty() => Some(word::QUESTS_WHILE_OPEN),
            _ => None,
        };
        let needing = tasks.iter().filter(|task| task.whole.needs).count();
        let needs = match needing {
            0 => say.say(word::QUESTS_NEEDS_NONE).to_string(),
            many => count(many, word::QUESTS_NEEDS_ONE, word::QUESTS_NEEDS_MANY, say),
        };
        // The one that waits longest. (While the person writes, none comes that was not there.)
        let asked = match held {
            Some(held) => questions.iter().find(|one| one.id == held),
            None => questions.first(),
        };
        let stand = if tasks.is_empty() { say.say(word::QUESTS_NOTHING).to_string() } else { stand(&tasks, &known, say) };
        let mut said = some([
            ("spoken", Some([say.say(word::QUESTS_LEAD), &needs, &stand].join(". "))),
            ("lead", Some(begins(say.say(word::QUESTS_LEAD)))),
            ("lead-open", (opened.quest.as_deref() == Some(LEAD)).then(|| opened.side.name().into())),
            ("needs", Some(needs)),
            ("state", (needing > 0).then(|| "needs-you".into())),
            ("stand", Some(stand)),
            ("note", note.map(|note| say.say(note).to_string())),
            ("done", (every_done > 0).then(|| say.fill(word::QUESTS_DONE, &[("count", &every_done.to_string())]))),
            ("all", (every_done > done.len()).then(|| say.fill(word::QUESTS_SHOW_ALL, &[("count", &every_done.to_string())]))),
            ("fewer", one(word::QUESTS_SHOW_FEWER, opened.all && every_done > LAST_DONE)),
            ("nothing", one(word::QUESTS_BEGIN, is_none)),
            ("about", one(word::QUESTS_ABOUT, is_none)),
            ("steps", is_none.then(|| [word::QUESTS_STEP_SAID, word::QUESTS_STEP_MADE, word::QUESTS_STEP_TRIED, word::QUESTS_STEP_TOLD].map(|step| format!("next: {}", say.say(step))).join("\n"))),
            ("signs", is_none.then(|| ["now", "waits", "made", "good", "wrong", "you"].map(|sign| format!("{sign}: {}", say.say(signs::meaning(sign)))).join("\n"))),
        ]);
        let asked = asked.map(|one| {
            said.extend(one.values.iter().filter(|(name, _)| !matches!(name.as_str(), "title" | "line")).cloned());
            one.id.clone()
        });
        let run = tasks.iter().filter(|task| !task.is_stopped).count();
        Shown { run, said, questions, asked, done, open, ..Shown::listed(&tasks, opened, say) }
    }

    /// Its records, by the object each is of.
    pub fn objects(&self) -> [(&'static str, Vec<Record>); 11] {
        [
            ("loops-said", vec![Record { id: "loops-said".to_string(), values: self.said.clone() }]),
            ("quest-questions", self.questions.clone()),
            ("loops-going", self.going.clone()),
            ("loops-done", self.done.clone()),
            ("loop-opened", self.open.opened.clone()),
            ("loop-asks", self.open.asks.clone()),
            ("loop-tries", self.open.tries.clone()),
            ("loop-who", self.open.who.clone()),
            ("loop-sides", self.open.sides.clone()),
            ("loop-tabs", self.open.tabs.clone()),
            ("loop-lines", self.open.lines.clone()),
        ]
    }
}

fn stopped(tasks: &[Task]) -> Vec<String> {
    tasks.iter().filter(|task| task.is_stopped).map(|task| task.whole.id.clone()).collect()
}

fn count(count: usize, one: Word, many: Word, say: &Language) -> String {
    if count == 1 { say.say(one).to_string() } else { say.fill(many, &[("count", &count.to_string())]) }
}

/// `3 are open · 1 is at work now · nothing is off`.
fn stand(tasks: &[Task], known: &Known, say: &Language) -> String {
    let words = |word: Word| say.say(word).to_string();
    let went = |how: Went| tasks.iter().filter(|task| task.went == how).count();
    let off = [(Went::Off, word::QUESTS_OFF_ONE, word::QUESTS_OFF_MANY), (Went::Wrong, word::QUESTS_WRONG_ONE, word::QUESTS_WRONG_MANY), (Went::Back, word::QUESTS_BACK_ONE, word::QUESTS_BACK_MANY)];
    let off = off.into_iter().map(|(how, one, many)| (went(how), one, many)).find(|(many, ..)| *many > 0).map_or_else(|| words(word::QUESTS_OFF_NONE), |(so_many, one, many)| count(so_many, one, many, say));
    let at_work = match tasks.iter().filter(|task| task.whole.is_at_work).count() {
        0 => words(word::QUESTS_AT_WORK_NONE),
        some => count(some, word::QUESTS_AT_WORK_ONE, word::QUESTS_AT_WORK_MANY, say),
    };
    let now = match known {
        Known::Not => words(word::QUESTS_NOT_KNOWN),
        Known::AsOf(time) => format!("{} {at_work}", say.fill(word::QUESTS_AS_OF, &[("time", time)])),
        Known::Now => at_work,
    };
    [count(tasks.len(), word::QUESTS_OPEN_ONE, word::QUESTS_OPEN_MANY, say), now, off].join(" · ")
}

/// A place for each task; for one in several parts one for each of these after it, and one where they come together.
fn places(tasks: &[Task], opened: &Opened, say: &'static Language) -> Vec<Record> {
    tasks.iter().flat_map(|task| places_of(task, tasks.len() >= MANY, opened, say)).collect()
}

/// The first word of a sign: without where it stands.
fn alone(sign: &str) -> &str {
    sign.split(' ').next().unwrap_or_default()
}

/// The steps as the element `flow` reads them.
fn flow(steps: &[Step]) -> String {
    steps.iter().map(|step| format!("{}: {}", step.sign, step.who)).collect::<Vec<_>>().join("\n")
}

/// The same with a line for each bar.
fn drawn(part: &Part) -> String {
    let bars = part.bars.iter().map(|bar| format!("{}: {}:{}", bar.sign, bar.number, if bar.called.is_empty() { String::new() } else { format!(" {}", bar.called) }));
    [flow(&part.steps)].into_iter().chain(bars).collect::<Vec<_>>().join("\n")
}

/// `is_small`: only itself, with its signs in one line.
fn places_of(task: &Task, is_small: bool, opened: &Opened, say: &'static Language) -> Vec<Record> {
    let Task { whole, parts, .. } = task;
    let is_open = |item: Option<&str>| (opened.quest.as_ref() == Some(&whole.id) && opened.item.as_deref() == item).then(|| opened.side.name().to_string());
    let state = |part: &Part| if part.needs { Some("needs-you".to_string()) } else { part.is_at_work.then(|| "working".to_string()) };
    let tell = |name: &str, steps: &[Step], more: [Option<&str>; 2]| {
        let steps = steps.iter().map(|step| format!("{}: {}", step.who, say.say(signs::meaning(alone(step.sign)))));
        [name.to_string()].into_iter().chain(steps).chain(more.into_iter().flatten().map(str::to_string)).collect::<Vec<_>>().join(". ")
    };
    // What there is to see of it now, with a way to stop it where nothing is heard for long.
    let now = |part: &Part| {
        some([("says", part.says.clone()), ("stop", part.is_quiet.then(|| say.say(word::QUESTS_STOP).to_string()))])
    };
    let base = |spoken: String| [("spoken", Some(spoken)), ("quest", Some(whole.id.clone())), ("name", Some(whole.name.clone())), ("open", is_open(None)), ("state", state(whole)), ("foot", Some(whole.stands.clone()))];
    let its = |values: Vec<(String, String)>| Record { id: whole.id.clone(), values: values.into_iter().chain(now(whole)).collect() };
    if is_small {
        // (Those in a frame, one for each part, wait for nobody beside them.)
        let beside = parts.iter().map(|part| {
            let is_said = |sign: &&str| matches!(*sign, "you" | "now" | "now back" | "waits" | "waits back" | "good" | "untried" | "again" | "stuck" | "left" | "off");
            let at = part.steps.iter().map(|step| step.sign).find(is_said).or(part.steps.first().map(|step| step.sign)).unwrap_or("next");
            format!("{} beside: ", at.trim_end_matches(" back"))
        });
        let own = whole.steps.iter().filter(|step| step.sign != SAID_BACK).map(|step| format!("{}: ", alone(step.sign)));
        let signs = beside.chain(own).collect::<Vec<_>>().join("\n");
        return vec![its(some(base(tell(&whole.name, &[], [Some(&whole.stands), None]))).into_iter().chain(some([("signs", Some(signs))])).collect())];
    }
    if parts.is_empty() {
        // (Of one that is only begun nobody but whoever leads is told, and how it stands says that.)
        let told = if whole.steps.len() > 1 { &whole.steps[..] } else { &[] };
        let spoken = tell(&whole.name, told, [whole.why.as_deref(), Some(&whole.stands)]);
        return vec![its(some(base(spoken)).into_iter().chain(some([("steps", Some(drawn(whole))), ("why", whole.why.clone())])).collect())];
    }
    let spoken = tell(&whole.name, &[], [Some(&whole.stands), None]);
    let mut places = vec![its(some([("spoken", Some(spoken)), ("quest", Some(whole.id.clone())), ("name", Some(whole.name.clone())), ("key", Some(whole.id.clone())), ("open", is_open(None)), ("state", state(whole))]))];
    places.extend(parts.iter().map(|part| {
        let values = some([
            ("spoken", Some(tell(&part.name, &part.steps, [part.why.as_deref(), Some(&part.stands)]))),
            ("quest", Some(whole.id.clone())),
            ("item", Some(part.id.clone())),
            ("name", Some(part.name.clone())),
            ("within", Some(whole.id.clone())),
            ("open", is_open(Some(&part.id))),
            ("state", state(part)),
            ("steps", Some(drawn(part))),
            ("why", part.why.clone()),
            ("foot", Some(part.stands.clone())),
        ]);
        Record { id: format!("{}/{}", whole.id, part.id), values: values.into_iter().chain(now(part)).collect() }
    }));
    let together = say.say(word::QUESTS_TOGETHER).to_string();
    let sign = whole.steps.last().map_or("next", |step| step.sign);
    let signs = [&together].into_iter().chain(whole.steps.iter().map(|step| &step.who)).map(|who| format!("{sign}: {who}")).collect::<Vec<_>>().join("\n");
    let joined = some([("spoken", Some(tell(&together, &whole.steps, [None, None]))), ("within", Some(whole.id.clone())), ("joins", Some("yes".into())), ("signs", Some(signs))]);
    places.push(Record { id: format!("{}/together", whole.id), values: joined });
    places
}

/// Those that have words.
pub fn some<const N: usize>(values: [(&str, Option<String>); N]) -> Vec<(String, String)> {
    values.into_iter().filter_map(|(name, words)| Some((name.to_string(), words.filter(|words| !words.trim().is_empty())?))).collect()
}

/// With a large letter, where it begins a line.
pub fn begins(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;

    use super::*;

    fn part(id: &str, steps: &[(&'static str, &str)]) -> Part {
        Part { id: id.into(), name: id.to_uppercase(), stands: "goes on".into(), steps: steps.iter().map(|(sign, who)| Step { sign, who: who.to_string() }).collect(), ..Part::default() }
    }

    /// The canvas takes what anybody tells: here somebody who is no super agent.
    #[test]
    fn whoever_tells_what_it_does_has_a_place_on_the_map() {
        let whole = Part { is_at_work: true, ..part("print", &[("next", "printer")]) };
        let halves = vec![part("top", &[("good", "press")]), Part { needs: true, is_quiet: true, ..part("back", &[("now", "press")]) }];
        let told = Told { tasks: vec![Task { whole, parts: halves, ..Task::default() }, Task { whole: Part { bars: vec![Bar { sign: "best", number: "7".into(), called: "2".into() }], ..part("fold", &[("made", "folder"), ("next", "printer")]) }, ..Task::default() }], ..Told::default() };
        let shown = Shown::of(told, &Opened { quest: Some("print".into()), item: Some("top".into()), ..Opened::default() }, None, &LANGUAGES[0]);
        let ids: Vec<&str> = shown.going.iter().map(|place| place.id.as_str()).collect();
        assert_eq!(ids, ["print", "print/top", "print/back", "print/together", "fold"]);
        assert_eq!((&*shown.going[1].words("open"), &*shown.going[2].words("state"), &*shown.going[0].words("state")), ("short", "needs-you", "working"));
        assert!(shown.going[2].some("stop").is_some() && shown.going[1].some("stop").is_none());
        assert_eq!(&*shown.going[4].words("steps"), "made: folder\nnext: printer\nbest: 7: 2");
        assert_eq!(shown.run, 2);
    }

    /// It knows nobody who works by name: that is what lets it be there without them.
    #[test]
    fn the_canvas_knows_nothing_of_who_works() {
        for (file, text) in [("mod.rs", include_str!("mod.rs")), ("map.rs", include_str!("map.rs")), ("signs.rs", include_str!("signs.rs"))] {
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for theirs in ["use chat::", " chat::", "(chat::", "use engine::", "crate::quests", "chat::quest"] {
                assert!(!code.contains(theirs), "{file} names {theirs}");
            }
        }
    }
}
