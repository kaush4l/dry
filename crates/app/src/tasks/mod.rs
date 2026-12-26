//! tasks: the canvas, for whoever works on something and tells what it does in one plain form. Nothing here knows who
//! that is: the super agent is one (`quests/missions.rs` fills the form), and another needs no change of this.
//!
//! ```text
//!   whoever works ─► Told: each task in a line, who works on the one that is shown, what is open ─► Shown: records
//!                                                                                                      │
//!                                         ui/pages/super-agent.md ─► map.rs, signs.rs draw them ◄──────┘
//! ```
//!
//! | file | what |
//! |---|---|
//! | `tasks/map.rs` | where each stands, the lines between them, and what is open beside them |
//! | `tasks/signs.rs` | the sign of how one stands, one of several to look at, and how much there is of something |

pub mod map;
pub mod signs;

use dry_core::Record;
use dry_core::ui::{Data, Language, Word, word};
use serde_json::{Value, json};

use crate::store::Store;

/// The document the page's own view is kept as: what is open, and whether all that is done is listed.
const VIEW: &str = "quests";
/// How many of those that are done are listed before the rest is asked for.
const LAST_DONE: usize = 8;

// ── What is told ─────────────────────────────────────────────────────────

/// All that whoever works on tasks tells of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// Those that are not done, in the order they were given.
    pub going: Vec<Task>,
    /// Those that are done, the last first, and how many there are in all.
    pub done: Vec<Task>,
    pub every_done: usize,
    /// Who works on the one that is shown: first the one that all others come from.
    pub places: Vec<Spot>,
    /// What needs the person (`ui/objects/loops-asks.md`), the one that waits longest first.
    pub asks: Vec<Record>,
    pub open: Open,
    /// No model is connected.
    pub is_modelless: bool,
    /// What else the person has to know about where the work goes on.
    pub note: Option<String>,
}

/// One that is worked on, or was, in a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: String,
    pub name: String,
    /// How it stands, by its sign (`signs::meaning`) and in a few words.
    pub sign: &'static str,
    pub stands: String,
    pub is_at_work: bool,
    /// How many work on it now.
    pub at_it: usize,
    pub needs: bool,
    /// The person stopped it.
    pub is_stopped: bool,
    /// Who works on it is what the map shows, so it is in no line.
    pub is_on_the_map: bool,
    /// It is what is open beside the map.
    pub is_open: bool,
    /// The buttons that start and end what it made: at most one is there.
    pub run: Option<String>,
    pub end: Option<String>,
}

/// Somebody who works, or something to be made that nobody is at yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    pub task: String,
    /// What a press on it opens, of the task; none: all of it.
    pub item: Option<String>,
    /// Of what it opens, the page; none: the first.
    pub page: Option<String>,
    pub name: String,
    pub sign: &'static str,
    /// What goes on there at this moment, in a line; and at its foot what it took.
    pub doing: Option<String>,
    pub foot: Option<String>,
    pub key: String,
    /// The key of the one it comes from, and of those it waits for.
    pub within: Option<String>,
    pub after: Vec<String>,
    pub is_at_work: bool,
    pub needs: bool,
    /// Whether it is what is open, and then where one step back leads: `yes` to the one it comes from, else a page of it.
    pub open: Option<String>,
}

/// The records of what is open; none: nothing is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Open {
    pub opened: Vec<Record>,
    /// What it asks the person.
    pub asks: Vec<Record>,
    pub tabs: Vec<Record>,
    /// The lines of its page: of the log, which is read from its end, or of any other.
    pub log: Vec<Record>,
    pub lines: Vec<Record>,
}

// ── What the person looks at ─────────────────────────────────────────────

/// What the page has open: a task, or one who works on it; which page of that, and what on the page is unfolded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub quest: Option<String>,
    pub item: Option<String>,
    pub page: Option<String>,
    /// By its number from 1: a call of the log, or a prompt.
    pub step: Option<usize>,
    /// A file, or a folder that is unfolded, by its path.
    pub file: Option<String>,
    /// All that is done is listed.
    pub all: bool,
}

impl Opened {
    pub fn read(store: &dyn Store) -> Opened {
        let kept = store.read(VIEW).map(|found| found.tree).unwrap_or_default();
        let word = |name: &str| kept["opened"][name].as_str().filter(|word| !word.is_empty()).map(str::to_string);
        Opened { quest: word("quest"), item: word("item"), page: word("page"), step: word("step").and_then(|word| word.parse().ok()), file: word("file"), all: word("all").as_deref() == Some("yes") }
    }

    /// How many of those that are done are listed.
    pub fn most_done(&self) -> usize {
        if self.all { usize::MAX } else { LAST_DONE }
    }

    pub fn keep(&self, store: &dyn Store) -> Result<(), String> {
        let words = |words: &Option<String>| words.clone().unwrap_or_default();
        let opened = json!({ "quest": words(&self.quest), "item": words(&self.item), "page": words(&self.page), "step": self.step.map(|step| step.to_string()).unwrap_or_default(), "file": words(&self.file), "all": if self.all { "yes" } else { "no" } });
        store.write(VIEW, None, &json!({ "opened": opened }), &Value::Null)
    }
}

// ── What the page shows ──────────────────────────────────────────────────

/// The records of the page's objects.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Shown {
    /// How many go on, whether or not they need the person: neither done nor stopped.
    pub run: usize,
    /// Those that were stopped, by their names: they wait for nothing but the person's word to go on.
    pub stopped: Vec<String>,
    pub said: Vec<(String, String)>,
    pub places: Vec<Record>,
    /// The one question that stands over the map.
    pub asks: Vec<Record>,
    pub going: Vec<Record>,
    pub done: Vec<Record>,
    pub opened: Vec<Record>,
    pub open_asks: Vec<Record>,
    pub tabs: Vec<Record>,
    pub log: Vec<Record>,
    pub lines: Vec<Record>,
}

/// How many tasks need the person, by the records of the page.
pub fn need_you(data: &Data) -> usize {
    data.records("loops-going").iter().filter(|task| &*task.words("state") == "needs-you").count()
}

// (A browser's page shows what a computer made of them: `quests/far.rs`.)
#[cfg_attr(target_family = "wasm", allow(dead_code))]
impl Shown {
    /// `held`: whose question stands there while the person writes; no other takes its place then.
    pub fn of(told: Told, opened: &Opened, held: Option<&str>, say: &'static Language) -> Shown {
        let Told { going, done, every_done, places, asks, open, is_modelless, note } = told;
        let is_none = going.is_empty() && every_done == 0;
        let word = |word: Word, is_there: bool| is_there.then(|| say.say(word).to_string());
        let counted = |many: usize, none: Word, one: Word, more: Word| match many {
            0 => say.say(none).to_string(),
            1 => say.say(one).to_string(),
            many => say.fill(more, &[("count", &many.to_string())]),
        };
        let needing = going.iter().filter(|task| task.needs).count();
        let at_work: usize = going.iter().map(|task| task.at_it).sum();
        let is_other = going.iter().chain(&done).any(|task| !task.is_on_the_map);
        let said = some([
            ("needs", (!is_none).then(|| counted(needing, word::QUESTS_NEEDS_NONE, word::QUESTS_NEEDS_ONE, word::QUESTS_NEEDS_MANY))),
            ("stand", (!is_none).then(|| counted(at_work, word::QUESTS_AT_WORK_NONE, word::QUESTS_AT_WORK_ONE, word::QUESTS_AT_WORK_MANY))),
            ("state", (needing > 0).then(|| "needs-you".into()).or_else(|| (at_work > 0).then(|| "working".into()))),
            ("stop-all", word(word::QUESTS_STOP_ALL, at_work > 0)),
            // (With nothing given yet, the card above says it.)
            ("note", word(word::QUESTS_NO_MODEL, is_modelless && !going.is_empty()).or(note)),
            ("others", word(word::QUESTS_OTHERS, is_other && !places.is_empty())),
            ("all", (every_done > done.len()).then(|| say.fill(word::QUESTS_SHOW_ALL, &[("count", &every_done.to_string())]))),
            ("fewer", word(word::QUESTS_SHOW_FEWER, opened.all && every_done > LAST_DONE)),
        ]);
        // The one that waits longest. (While the person writes, none comes that was not there.)
        let asked = match held {
            Some(held) => asks.iter().find(|one| one.id == held),
            None => asks.first(),
        };
        Shown {
            run: going.iter().filter(|task| !task.is_stopped).count(),
            stopped: going.iter().filter(|task| task.is_stopped).map(|task| task.id.clone()).collect(),
            said,
            places: places.iter().map(|spot| placed(spot, say)).collect(),
            asks: asked.cloned().into_iter().collect(),
            going: going.iter().map(|task| lined(task, say)).collect(),
            done: done.iter().map(|task| lined(task, say)).collect(),
            opened: open.opened,
            open_asks: open.asks,
            tabs: open.tabs,
            log: open.log,
            lines: open.lines,
        }
    }

    /// Its records, by the object each is of.
    pub fn objects(&self) -> [(&'static str, Vec<Record>); 10] {
        [
            ("loops-said", vec![Record { id: "loops-said".to_string(), values: self.said.clone() }]),
            ("loops-asks", self.asks.clone()),
            ("loop-places", self.places.clone()),
            ("loops-going", self.going.clone()),
            ("loops-done", self.done.clone()),
            ("loop-opened", self.opened.clone()),
            ("loop-asks", self.open_asks.clone()),
            ("loop-tabs", self.tabs.clone()),
            ("loop-log", self.log.clone()),
            ("loop-lines", self.lines.clone()),
        ]
    }
}

#[cfg_attr(target_family = "wasm", allow(dead_code))]
fn state(is_at_work: bool, needs: bool) -> Option<String> {
    if needs { Some("needs-you".into()) } else { is_at_work.then(|| "working".into()) }
}

#[cfg_attr(target_family = "wasm", allow(dead_code))]
fn lined(task: &Task, say: &Language) -> Record {
    let is_said = !task.is_on_the_map;
    let values = some([
        ("quest", Some(task.id.clone())),
        ("name", Some(task.name.clone())),
        ("line", is_said.then(|| task.name.clone())),
        ("sign", Some(task.sign.into())),
        ("foot", Some(task.stands.clone())),
        ("state", state(task.is_at_work, task.needs)),
        ("spoken", Some([&task.name, say.say(signs::meaning(task.sign)), &task.stands].join(". "))),
        ("open", task.is_open.then(|| "yes".into())),
        ("run", task.run.clone().filter(|_| is_said)),
        ("end", task.end.clone().filter(|_| is_said)),
    ]);
    Record { id: task.id.clone(), values }
}

#[cfg_attr(target_family = "wasm", allow(dead_code))]
fn placed(spot: &Spot, say: &Language) -> Record {
    let spoken: Vec<String> = [Some(spot.name.clone()), Some(say.say(signs::meaning(spot.sign)).to_string()), spot.doing.clone(), spot.foot.clone()].into_iter().flatten().collect();
    let values = some([
        ("spoken", Some(spoken.join(". "))),
        ("quest", Some(spot.task.clone())),
        ("item", spot.item.clone()),
        ("page", spot.page.clone()),
        ("name", Some(spot.name.clone())),
        ("sign", Some(spot.sign.into())),
        ("about", spot.doing.clone()),
        ("foot", spot.foot.clone()),
        ("key", Some(spot.key.clone())),
        ("within", spot.within.clone()),
        ("after", Some(spot.after.join(" "))),
        ("state", state(spot.is_at_work, spot.needs)),
        ("open", spot.open.clone()),
    ]);
    Record { id: format!("{}/{}", spot.task, spot.key), values }
}

/// Those that have words.
pub fn some<const N: usize>(values: [(&str, Option<String>); N]) -> Vec<(String, String)> {
    values.into_iter().filter_map(|(name, words)| Some((name.to_string(), words.filter(|words| !words.trim().is_empty())?))).collect()
}

#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;

    use super::*;

    /// The canvas takes what anybody tells: here somebody who is no super agent.
    #[test]
    fn whoever_tells_what_it_does_has_a_place_on_the_map() {
        let task = |id: &str| Task { id: id.into(), name: id.to_uppercase(), sign: "now", stands: "goes on".into(), is_at_work: true, at_it: 2, ..Task::default() };
        let told = Told {
            going: vec![Task { is_on_the_map: true, ..task("print") }, Task { needs: true, is_stopped: true, ..task("fold") }],
            places: vec![Spot { task: "print".into(), name: "Print".into(), sign: "now", key: "press".into(), ..Spot::default() }, Spot { task: "print".into(), key: "back".into(), within: Some("press".into()), needs: true, ..Spot::default() }],
            asks: vec![Record { id: "fold".into(), values: vec![] }, Record { id: "print".into(), values: vec![] }],
            ..Told::default()
        };
        let shown = Shown::of(told.clone(), &Opened::default(), None, &LANGUAGES[0]);
        assert_eq!((shown.run, &shown.stopped[..]), (1, &["fold".to_string()][..]));
        assert_eq!((shown.places[1].id.as_str(), &*shown.places[1].words("state")), ("print/back", "needs-you"));
        assert!(shown.going[0].some("line").is_none() && shown.going[1].some("line").is_some(), "one that is on the map is in no line");
        assert_eq!(shown.asks[0].id, "fold");
        assert!(shown.said.contains(&("stand".into(), "4 are at work now".into())), "those who work are counted: {:?}", shown.said);
        // While the person writes, the question that is there stays.
        assert_eq!(Shown::of(told.clone(), &Opened::default(), Some("print"), &LANGUAGES[0]).asks[0].id, "print");
        assert!(Shown::of(told, &Opened::default(), Some(""), &LANGUAGES[0]).asks.is_empty());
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
