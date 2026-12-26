//! Checks the files in `ui/` and writes the elements as Rust. The build runs
//! this (build.rs) before the core compiles, and the app again as it starts
//! and for what is saved while it runs, so it knows nothing of the app:
//! text in, what was read and a list of problems out (`Ui::add`).
//!
//! One thing has one name, and its path is its name. An element's file
//! (`ui/elements/button.md`) is its contract: the data it takes, and the
//! looks and sizes it has. A page's file (`ui/pages/home.md`) says which
//! elements sit in which region, each by its path: `button.quiet.small` is
//! a button, in its look `quiet` and its size `small`. The lines inside an
//! element's are what it holds.
//!
//! An object's file (`ui/objects/projects.md`) says what one record holds.
//! A component's file (`ui/components/project-card.md`) is only a layout,
//! with a record's words where it says, `{title}`. A page puts the two
//! together, `- project-card: projects`: one card per project. A form fills
//! in an object the same way, `- form: projects`.
//!
//! A page says which of the records it shows, and in what order
//! (`- order: year`, `- only: seen = no`), and counts them in its words,
//! `{count films, seen = no}`: code does both, whenever the page is filled.
//!
//! Words a person reads are written where they show, or pointed at by
//! their key: `- label.heading: {home.its-runs}` shows what `ui/words/` says
//! under `## home`, `- its-runs`, in the language the app is in (`worded`).
//!
//! None of them has a word for a colour or a size in pixels: those are the
//! theme's, so a fix for one place only cannot be written.

use std::fmt::Write as _;

use super::chart::Chart;
use super::days::Days;
use super::outline::{self, Line, Outline, is_name};

/// The regions of a page, as a file names them. (`Region` in page.rs, which
/// the build cannot use; a test holds the two together.)
pub const REGIONS: [&str; 5] = ["header", "left", "content", "right", "footer"];

/// The pinned pages: the three every person finds in the same place, in
/// the order the page list shows them. The first is the page the app opens
/// on (the dashboard: how everything stands); the second is where the work
/// with an engine is done (home); the last closes the list, after every
/// other page (settings). They always exist and keep their names: the build
/// stops without one, and no tool takes one away, renames it or leaves it
/// out of the list. What one shows may still be changed: a file saved under
/// a pinned page's name is shown in place of the shipped one (`Ui::add`),
/// and the shipped one is still in the app, to be put back.
///
/// It is here, and not in `ui/layout.md`, because a theme carries a
/// `layout.md` of its own: a list kept there could be dropped by a theme.
pub const PINNED: [&str; 3] = ["dashboard", "home", "settings"];

/// The sizes an element may have (`Size` in ui/mod.rs).
const SIZES: [&str; 3] = ["small", "medium", "large"];

/// What an element takes, from its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Contract {
    pub name: String,
    pub about: String,
    /// The first one's value is the words on the element's own line.
    pub data: Vec<Datum>,
    /// The looks it has; the first is the one it has when none is asked for.
    pub looks: Vec<String>,
    /// Its sizes; the first, likewise.
    pub sizes: Vec<String>,
    pub holds: Holds,
    /// The widths and heights it folds and grows by, in px, by name: what
    /// a page cannot say, and a theme may (its `components.md`).
    pub measures: Vec<(String, f32)>,
}

/// What an element holds, inside its own line.
#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    Nothing,
    /// Any elements.
    Elements,
    /// Parts of its own, each called `part`: one line of words, and
    /// what may sit inside that line. (Tabs hold tabs, each with its words
    /// and the elements it shows.)
    Parts { part: String, inside: Inside },
}

/// What sits inside a part's line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inside {
    Nothing,
    /// Any elements.
    Elements,
    /// `- call: some-tool`: what picking the part does.
    Tool,
}

/// One value an element takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Datum {
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    /// Words that may be left out.
    OptionalText,
    Number,
    /// A number that may be left out.
    OptionalNumber,
    /// `yes` or `no`; left out, no.
    YesNo,
    /// One of the app's tools, to call; left out, none. The lines inside
    /// it are what the tool is called with.
    Tool,
    /// An object to fill in (a form's); left out, none, or in a component
    /// the record shown. The element's parts are then a field per value.
    Object,
    /// One value of an object with one record, `preferences.theme`: changed
    /// as soon as it is picked or typed.
    Value,
}

impl Kind {
    /// How an element's file writes it.
    fn read(written: &str) -> Option<Kind> {
        match written {
            "text" => Some(Kind::Text),
            "text, optional" => Some(Kind::OptionalText),
            "number" => Some(Kind::Number),
            "number, optional" => Some(Kind::OptionalNumber),
            "yes or no" => Some(Kind::YesNo),
            "tool" => Some(Kind::Tool),
            "object" => Some(Kind::Object),
            "value" => Some(Kind::Value),
            _ => None,
        }
    }

    /// How an element's file writes it, for whoever reads it.
    pub fn written(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::OptionalText => "text, optional",
            Kind::Number => "number",
            Kind::OptionalNumber => "number, optional",
            Kind::YesNo => "yes or no",
            Kind::Tool => "tool",
            Kind::Object => "object",
            Kind::Value => "value",
        }
    }

    /// The Rust type that holds it.
    fn rust(self) -> &'static str {
        match self {
            Kind::Text => "Words",
            Kind::OptionalText => "Option<Words>",
            Kind::Number => "f32",
            Kind::OptionalNumber => "Option<f32>",
            Kind::YesNo => "bool",
            Kind::Tool | Kind::Object => "Option<Call>",
            Kind::Value => "Change",
        }
    }

    /// Whether an element can do without it.
    fn optional(self) -> bool {
        matches!(self, Kind::OptionalText | Kind::OptionalNumber | Kind::YesNo | Kind::Tool | Kind::Object)
    }
}

/// One element a page puts in a region, or inside another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Placed {
    /// Unique on the page. It holds a `/`, which an id a person or a model
    /// gives cannot (tools.rs), so the two never meet.
    pub id: String,
    pub region: String,
    /// The element's name.
    pub element: String,
    /// Each value given, by name.
    pub data: Vec<(String, String)>,
    /// Each tool it calls, by the name of the value that says so.
    pub calls: Vec<(String, Called)>,
    /// The look and the size it has; none when the element has none.
    pub look: Option<String>,
    pub size: Option<String>,
    /// The elements inside it.
    pub elements: Vec<Placed>,
    pub parts: Vec<PlacedPart>,
    /// The records it shows, one each: it is a component, and `elements`
    /// are what shows when there are none.
    pub shows: Option<Shows>,
    /// What it fills in: it is a form of an object.
    pub fills: Option<Fills>,
    /// What each `{count films}` in its words, and in its parts', counts.
    pub counts: Vec<(String, Count)>,
    /// The line it is on.
    pub number: usize,
}

/// What a component on a page shows: each record of an object, in its layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Shows {
    pub object: String,
    pub values: Vec<Value>,
    pub order: Order,
    /// Which of them: those of which all of this is so.
    pub only: Vec<Only>,
    /// The component's layout, read for this object. Its ids start where it
    /// is put (`{at}`), which only the page and the record know.
    pub layout: Vec<Placed>,
}

/// In which order records stand: as they were added, or by one of their values.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Order {
    pub by: Option<Value>,
    /// The one added last, or with the highest value, first.
    pub turned: bool,
}

/// What must be so of a record for it to be shown, or counted: `seen = no`.
#[derive(Clone, Debug, PartialEq)]
pub struct Only {
    pub value: Value,
    /// As a record keeps it.
    pub is: String,
}

/// What `{count films, seen = no}` counts.
#[derive(Clone, Debug, PartialEq)]
pub struct Count {
    pub object: String,
    pub only: Vec<Only>,
}

/// What a form fills in: an object's values, each in a field of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Fills {
    pub object: String,
    /// The app keeps it, not the state: only what the form shows is sent.
    pub live: bool,
    /// Whether it changes the record shown (in a component), or adds one.
    pub changes: bool,
    /// The fields, in order.
    pub fields: Vec<Field>,
    /// The values it has no field for: a change keeps them as they are.
    pub rest: Vec<String>,
}

/// One field of a form: its words, and the value it fills in.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub words: String,
    pub value: Value,
    /// Picked, not typed: the object whose records are offered, and the
    /// value that stands for each, its first.
    pub offers: Option<(String, String)>,
}

/// One part of a placed element: its words, and what is inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedPart {
    pub words: String,
    pub call: Option<Called>,
    pub elements: Vec<Placed>,
}

/// One of the app's tools, and what a page calls it with.
#[derive(Clone, Debug, PartialEq)]
pub struct Called {
    pub tool: String,
    pub with: Vec<(String, Given)>,
    /// The line it is on.
    pub number: usize,
}

/// A route a page names in `## api`: a name of its own for one of the
/// app's tools, with some of what the tool is called with fixed.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    pub name: String,
    pub call: Called,
}

/// What a tool's argument is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Words(String),
    /// The record's value of this name, in a component; `id` is its id.
    Field(String),
    /// Values of its own, by name.
    Lines(Vec<(String, Given)>),
}

/// A component, from its file: a layout, and the words a record gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub name: String,
    pub about: String,
    /// The file it is from, for what is wrong when a page shows it.
    file: String,
    /// The layout as written: read again for each object a page shows in it.
    lines: Vec<Line>,
    /// The layout read alone, whatever it shows.
    pub layout: Vec<Placed>,
}

/// One value an object holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub name: String,
    pub kind: ValueKind,
    /// What a form says in its field while it is empty.
    pub hint: Option<String>,
}

/// What a value is, so how a component shows it and a form asks for it.
#[derive(Clone, Debug, PartialEq)]
pub enum ValueKind {
    Text,
    /// Words that may be left out, and the element showing them with them.
    OptionalText,
    /// The same, of many lines: a form asks for it in a box of lines, each with its number.
    Lines,
    /// A folder on the person's machine, that may be left out: its path is
    /// typed, or picked from the system's own folders where there are any.
    Folder,
    /// Words with a comma between: an element showing it on its own line
    /// comes once for each.
    List,
    /// `yes` or `no`, no while it is blank: turned on or off.
    YesNo,
    Number,
    OptionalNumber,
    /// A number, and the one it is where nobody gives another: a form opens with it.
    NumberOr(String),
    /// A day, kept as `2026-05-01` and picked from a calendar.
    Date,
    OptionalDate,
    /// The first value of one of another object's records: picked, not typed.
    OneOf(String),
    /// Counted by the app each day from the record's other values: never asked for, never kept.
    Days(Days),
}

/// Every kind a value may be, as an object's file writes it.
const VALUE_KINDS: &str = "`text`, `text, optional`, `lines, optional`, `folder, optional`, `list`, `yes or no`, `number`, `number, optional`, `number, default 21`, `date`, `date, optional`, `one of some-object`, `days until some-date`, `days since some-date` or `days until some-date + some-number`";

impl ValueKind {
    /// How an object's file writes it.
    fn read(written: &str) -> Option<ValueKind> {
        match written {
            "text" => Some(ValueKind::Text),
            "text, optional" => Some(ValueKind::OptionalText),
            "lines, optional" => Some(ValueKind::Lines),
            "folder, optional" => Some(ValueKind::Folder),
            "list" => Some(ValueKind::List),
            "yes or no" | "yes or no, optional" => Some(ValueKind::YesNo),
            "number" => Some(ValueKind::Number),
            "number, optional" => Some(ValueKind::OptionalNumber),
            "date" => Some(ValueKind::Date),
            "date, optional" => Some(ValueKind::OptionalDate),
            _ => {
                let one_of = || written.strip_prefix("one of ").filter(|object| is_name(object)).map(|object| ValueKind::OneOf(object.to_string()));
                let usual = || written.strip_prefix("number, optional, default ").or(written.strip_prefix("number, default "));
                let number_or = || usual().map(str::trim).filter(|usual| !usual.is_empty() && ValueKind::Number.kept(usual).is_ok()).map(|usual| ValueKind::NumberOr(usual.to_string()));
                one_of().or_else(number_or).or_else(|| Days::read(written).map(ValueKind::Days))
            }
        }
    }

    /// How it is written, for the reference.
    pub fn written(&self) -> String {
        match self {
            ValueKind::Text => "text".to_string(),
            ValueKind::OptionalText => "text, optional".to_string(),
            ValueKind::Lines => "lines, optional".to_string(),
            ValueKind::Folder => "folder, optional".to_string(),
            ValueKind::List => "list".to_string(),
            ValueKind::YesNo => "yes or no".to_string(),
            ValueKind::Number => "number".to_string(),
            ValueKind::OptionalNumber => "number, optional".to_string(),
            ValueKind::NumberOr(usual) => format!("number, default {usual}"),
            ValueKind::Date => "date".to_string(),
            ValueKind::OptionalDate => "date, optional".to_string(),
            ValueKind::OneOf(object) => format!("one of {object}"),
            ValueKind::Days(days) => days.written(),
        }
    }

    /// Whether the app counts it, so that nobody is asked for it.
    pub fn is_counted(&self) -> bool {
        matches!(self, ValueKind::Days(_))
    }

    /// What it is where nobody gives another.
    pub fn usual(&self) -> Option<&str> {
        match self {
            ValueKind::NumberOr(usual) => Some(usual),
            _ => None,
        }
    }

    /// Whether it is read as a number.
    fn is_number(&self) -> bool {
        matches!(self, ValueKind::Number | ValueKind::OptionalNumber | ValueKind::NumberOr(_) | ValueKind::Days(_))
    }

    /// Whether a record must have it.
    pub fn needed(&self) -> bool {
        matches!(self, ValueKind::Text | ValueKind::Number | ValueKind::Date | ValueKind::OneOf(_))
    }

    /// Whether what shows it is left out with it while it is blank.
    pub fn may_be_blank(&self) -> bool {
        matches!(self, ValueKind::OptionalText | ValueKind::Lines | ValueKind::Folder | ValueKind::OptionalNumber | ValueKind::OptionalDate | ValueKind::Days(_))
    }

    /// `words` as a record keeps a value of this kind, or why they are none. Blank is blank.
    pub fn kept(&self, words: &str) -> Result<String, String> {
        let trimmed = words.trim();
        match self {
            _ if trimmed.is_empty() => Ok(String::new()),
            ValueKind::YesNo => match trimmed.to_lowercase().as_str() {
                "yes" | "true" | "on" => Ok("yes".to_string()),
                "no" | "false" | "off" => Ok("no".to_string()),
                _ => Err(format!("`{trimmed}`: write yes or no")),
            },
            kind if kind.is_number() => match trimmed.parse::<f64>() {
                Ok(number) if number.is_finite() => Ok(trimmed.to_string()),
                _ => Err(format!("`{trimmed}` is not a number: digits, with a dot before the decimals, as `8.5`")),
            },
            ValueKind::Date | ValueKind::OptionalDate if is_day(trimmed) => Ok(trimmed.to_string()),
            ValueKind::Date | ValueKind::OptionalDate => Err(format!("`{trimmed}` is not a day: year, month and day, as `2026-05-01`")),
            _ => Ok(words.to_string()),
        }
    }
}

/// Whether a yes or no says yes. Blank, or words that are neither, is no.
pub fn is_yes(words: &str) -> bool {
    ValueKind::YesNo.kept(words).is_ok_and(|words| words == "yes")
}

/// Whether `words` are a day there is, `2026-05-01`.
fn is_day(words: &str) -> bool {
    day(words).is_some()
}

/// The year, month and day of `2026-05-01`; none when there is no such day.
pub(super) fn day(words: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = words.split('-').collect();
    let [year, month, day] = parts.as_slice() else { return None };
    let is_written = (year.len(), month.len(), day.len()) == (4, 2, 2) && parts.iter().all(|part| part.bytes().all(|byte| byte.is_ascii_digit()));
    let number = |part: &str| part.parse::<u32>().unwrap_or_default();
    let (year, month, day) = (number(year), number(month), number(day));
    let days = match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    };
    (is_written && (1..=days).contains(&day)).then_some((year, month, day))
}

/// What an `order` may say beside a value's name, and whether it turns them round.
const WAYS: [(&str, bool); 12] = [
    ("highest first", true), ("largest first", true), ("latest first", true), ("newest first", true), ("yes first", true), ("descending", true),
    ("lowest first", false), ("smallest first", false), ("earliest first", false), ("oldest first", false), ("no first", false), ("ascending", false),
];

impl Order {
    /// `newest first`, `oldest first`, `year`, or `year, highest first`.
    fn read(written: &str, object: &Object) -> Option<Order> {
        let way = |words: &str| WAYS.iter().find(|(way, _)| *way == words.trim().to_lowercase()).map(|(_, turned)| *turned);
        let (first, rest) = written.split_once(',').map_or((written, None), |(first, rest)| (first, Some(rest)));
        match (object.value(&named(first)), rest) {
            (Some(value), None) => Some(Order { by: Some(value.clone()), turned: false }),
            (Some(value), Some(rest)) => Some(Order { by: Some(value.clone()), turned: way(rest)? }),
            (None, None) => ["newest first", "oldest first"].contains(&written.trim().to_lowercase().as_str()).then(|| Order { by: None, turned: way(written) == Some(true) }),
            (None, Some(_)) => None,
        }
    }

    /// How a page writes it; nothing for the order they were added in.
    pub fn written(&self) -> Option<String> {
        match (&self.by, self.turned) {
            (None, false) => None,
            (None, true) => Some("newest first".to_string()),
            (Some(value), false) => Some(value.name.clone()),
            (Some(value), true) => Some(format!("{}, highest first", value.name)),
        }
    }

    /// `records` in this order, given how each says a value: numbers by how large they are, days by
    /// how early, words by their letters. One with nothing there, or nothing that can be read, is last.
    pub fn sort<R>(&self, records: &mut [R], says: impl Fn(&R, &str) -> String) {
        let Some(value) = &self.by else {
            if self.turned {
                records.reverse();
            }
            return;
        };
        let words = |record: &R| says(record, &value.name).trim().to_lowercase();
        let number = |words: &str| words.parse::<f64>().ok().filter(|number| number.is_finite());
        // (Kept as text, they may be numbers all the same: 9 stands before 10.)
        let is_numbers = value.kind.is_number() || (value.kind != ValueKind::YesNo && records.iter().map(words).all(|words| words.is_empty() || number(&words).is_some()));
        let stands = |record: &R| -> Option<(f64, String)> {
            let words = words(record);
            match value.kind {
                ValueKind::YesNo => Some((if is_yes(&words) { 1. } else { 0. }, String::new())),
                _ if is_numbers => number(&words).map(|number| (number, String::new())),
                _ if words.is_empty() || value.kind.kept(&words).is_err() => None,
                _ => Some((0., words)),
            }
        };
        records.sort_by(|a, b| match (stands(a), stands(b)) {
            (Some(a), Some(b)) => {
                let as_it_is = a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1));
                if self.turned { as_it_is.reverse() } else { as_it_is }
            }
            (a, b) => a.is_none().cmp(&b.is_none()),
        });
    }
}

impl Only {
    /// `seen = no`, or why it asks for nothing that can be looked up.
    fn read(written: &str, object: &Object) -> Result<Only, String> {
        let example = || {
            let value = object.values.iter().find(|value| value.kind == ValueKind::YesNo).or(object.values.first());
            value.map(|value| format!("{} = {}", value.name, if value.kind == ValueKind::YesNo { "yes" } else { "some words" })).unwrap_or_default()
        };
        let (name, is) = written.split_once(['=', ':']).unwrap_or((written, ""));
        let Some(value) = object.value(&named(name)) else {
            return Err(format!("`{written}`: write one of {}'s values and what it is, `{}` ({}); more or less than something, or a part of the words, cannot be asked for", object.name, example(), object.names()));
        };
        let is = value.kind.kept(is).map_err(|why| format!("`{written}`: {why}"))?;
        // (`only: seen` alone can only mean that it is.)
        let is = if is.is_empty() && value.kind == ValueKind::YesNo && !written.contains(['=', ':']) { "yes".to_string() } else { is };
        if is.is_empty() {
            return Err(format!("`{written}`: say what it is, `{}`", example()));
        }
        Ok(Only { value: value.clone(), is: is.trim().to_string() })
    }

    pub fn written(&self) -> String {
        format!("{} = {}", self.value.name, self.is)
    }

    /// Whether it is so of a record that says `words` there.
    pub fn holds(&self, words: &str) -> bool {
        let same = |one: &str| one.trim().to_lowercase() == self.is.to_lowercase();
        match self.value.kind {
            ValueKind::YesNo => is_yes(words) == is_yes(&self.is),
            ref kind if kind.is_number() => words.trim().parse::<f64>().ok() == self.is.parse::<f64>().ok(),
            ValueKind::List => words.split(',').any(same),
            _ => same(words),
        }
    }
}

/// What a page writes in braces to count records, `count films, seen = no`, or why that counts
/// nothing. `None`: it is not written as a count.
fn count(written: &str, scope: &Scope) -> Option<Result<Count, String>> {
    let rest = written.strip_prefix(COUNT)?;
    let mut parts = rest.split(',');
    let name = parts.next().unwrap_or_default().trim();
    Some(match (scope.given, object_named(Some(name), scope)) {
        (Record::None, Ok(object)) => parts.map(|part| Only::read(part.trim(), object)).collect::<Result<_, _>>().map(|only| Count { object: object.name.clone(), only }),
        (Record::None, Err(names)) => Err(format!("`{{{written}}}`: `{name}` is not an object ({names})")),
        _ => Err(format!("`{{{written}}}`: a page counts records, a component shows one: write it in the page's words")),
    })
}

/// What a count in braces starts with.
const COUNT: &str = "count ";

/// Read each count written in `words` into `placed`, and say what is wrong with one. Whether there was one.
fn counts(words: &str, placed: &mut Placed, number: usize, scope: &Scope, problems: &mut Problems) -> bool {
    let mut is_one = false;
    for written in values_in(words) {
        match count(written, scope) {
            // (In a reply a brace may be anything the model writes.)
            None | Some(Err(_)) if scope.reply => continue,
            None => continue,
            Some(Ok(count)) => placed.counts.push((written.to_string(), count)),
            Some(Err(problem)) => problems.add(number, problem),
        }
        is_one = true;
    }
    is_one
}

/// An object, from its file in `ui/objects/`: what each of its records
/// holds, and whether the app fills it while it runs (`## source`, `- app`)
/// instead of keeping what is saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub name: String,
    pub about: String,
    pub values: Vec<Value>,
    pub live: bool,
    /// Whether it has one record, always there (`- app: one`), whose id is
    /// the object's name.
    pub one: bool,
}

impl Object {
    /// The value with this name.
    fn value(&self, name: &str) -> Option<&Value> {
        self.values.iter().find(|value| value.name == name)
    }

    /// Its values' names, for a problem to list.
    fn names(&self) -> String {
        self.values.iter().map(|value| value.name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

/// A shipped record: its id, and its values, by name.
pub type Shipped = (String, Vec<(String, String)>);

/// One file of the UI: its folder (`pages`), its name (`home`), its text.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub folder: String,
    pub name: String,
    pub text: String,
}

/// One page, from its file: its elements, then the routes it names.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub name: String,
    pub placed: Vec<Placed>,
    pub routes: Vec<Route>,
}

/// Everything the files say, read and checked.
#[derive(Clone, Debug, Default)]
pub struct Ui {
    pub contracts: Vec<Contract>,
    pub objects: Vec<Object>,
    pub components: Vec<Component>,
    pub pages: Vec<Page>,
    /// The records that ship, by the object they are of.
    pub records: Vec<(String, Vec<Shipped>)>,
    /// What the files may point at by key: the words of one language.
    pub words: Words,
}

/// Words by their key, `home.its-runs`: what a file's `{home.its-runs}` shows.
pub type Words = std::sync::Arc<[(String, String)]>;

/// The key in `{home.its-runs}`, when that is all a value is. A value of a
/// record, `{title}`, has no dot, so the two never meet.
pub fn key_in(value: &str) -> Option<&str> {
    value_in(value).filter(|key| key.split_once('.').is_some_and(|(section, name)| is_name(section) && is_name(name)))
}

/// Put the words in the place of each key a file points at.
fn worded(outline: &mut Outline, words: &Words, problems: &mut Problems) {
    fn each(lines: &mut [Line], words: &Words, problems: &mut Problems) {
        for line in lines {
            if let Some(key) = line.value.as_deref().and_then(key_in).map(str::to_string) {
                let found = words.iter().find(|(known, _)| *known == key).map(|(_, words)| words.clone());
                if found.is_none() {
                    problems.add(line.number, format!("`{{{key}}}`: no word has this key in `ui/words/`"));
                }
                (line.value, line.word) = (Some(found.unwrap_or_else(|| key.clone())), Some(key));
            }
            each(&mut line.inside, words, problems);
        }
    }
    // (What a route is called with is no words: `api` reads it as written.)
    outline.sections.iter_mut().filter(|section| section.name != API).for_each(|section| each(&mut section.lines, words, problems));
}

impl Ui {
    /// Read `files` beside what is read already: a name it has is taken. A
    /// file with a mistake is left out, and every mistake is said. `root` is
    /// where the files are, as a problem names them: `ui/`. Of what is saved
    /// while the app runs (no `root`), a page named as a shipped one
    /// is the person's own content for it: read well, it takes
    /// the shipped one's place in the order; with a mistake it is left out
    /// as any file is, so the shipped one still shows.
    pub fn add(&mut self, root: &str, files: &[File]) -> Vec<String> {
        let mut problems = Vec::new();
        let in_folder = |folder: &'static str| {
            let of = files.iter().filter(move |file| file.folder == folder);
            of.map(move |file| (format!("{root}{folder}/{}.md", file.name), file.name.as_str(), file.text.as_str()))
        };
        let taken = |path: &str, name: &str, one: &str| format!("{path}: `{name}` is {one} the app ships: another name");

        for (path, name, text) in in_folder("elements") {
            contract(&path, name, text).map_or_else(|found| problems.extend(found), |read| self.contracts.push(read));
        }
        problems.extend(clashes(&self.contracts));

        let ships = self.objects.len();
        for (path, name, text) in in_folder("objects") {
            if self.objects[..ships].iter().any(|object| object.name == name) {
                problems.push(taken(&path, name, "an object"));
                continue;
            }
            object(&path, name, text, &self.words).map_or_else(|found| problems.extend(found), |read| self.objects.push(read));
        }
        // What is picked is another object's: all are read before any is asked for.
        let names: Vec<String> = self.objects.iter().map(|object| object.name.clone()).collect();
        self.objects.retain(|object| {
            let unknown = object.values.iter().filter_map(|value| match &value.kind {
                ValueKind::OneOf(other) if !names.contains(other) => Some((&value.name, other)),
                _ => None,
            });
            let found: Vec<String> = unknown
                .map(|(name, other)| format!("{root}objects/{}.md: `{name}`: `{other}` is not an object ({})", object.name, names.join(", ")))
                .collect();
            problems.extend(found.iter().cloned());
            found.is_empty()
        });

        let ships = self.components.len();
        for (path, name, text) in in_folder("components") {
            if self.components[..ships].iter().any(|component| component.name == name) {
                problems.push(taken(&path, name, "a component"));
                continue;
            }
            component(&path, name, text, &self.contracts, &self.words).map_or_else(|found| problems.extend(found), |read| self.components.push(read));
        }

        for file in files {
            let Some(object) = file.folder.strip_prefix("data/") else { continue };
            let path = format!("{root}{}/{}.md", file.folder, file.name);
            match record(&path, &file.name, &file.text) {
                Ok(values) => {
                    let wrong = record_problems(&format!("{root}{}", file.folder), object, &(file.name.clone(), values.clone()), &self.objects);
                    problems.extend(wrong.iter().filter(|one| !problems.contains(one)).cloned().collect::<Vec<_>>());
                    if wrong.is_empty() {
                        match self.records.iter_mut().find(|(name, _)| name == object) {
                            Some((_, records)) => records.push((file.name.clone(), values)),
                            None => self.records.push((object.to_string(), vec![(file.name.clone(), values)])),
                        }
                    }
                }
                Err(found) => problems.extend(found),
            }
        }

        let ships = self.pages.len();
        for (path, name, text) in in_folder("pages") {
            // What is saved is kept by one name, with no folders.
            if root.is_empty() && name.contains('/') {
                problems.push(format!("{path}: a page added while the app runs has no folder: a name without `/`"));
                continue;
            }
            // The person's own file is shown in place of the shipped one,
            // where that one is.
            let shipped = self.pages[..ships].iter().position(|page| page.name == name);
            if shipped.is_some() && !root.is_empty() {
                problems.push(taken(&path, name, "a page"));
                continue;
            }
            match (page(&path, name, text, self), api(&path, name, text)) {
                (Ok(placed), Ok(routes)) => {
                    let silent = self.silent(&path, &placed);
                    if silent.is_empty() {
                        let read = Page { name: name.to_string(), placed, routes };
                        match shipped {
                            Some(at) => self.pages[at] = read,
                            None => self.pages.push(read),
                        }
                    }
                    problems.extend(silent);
                }
                (placed, routes) => problems.extend(placed.err().into_iter().chain(routes.err()).flatten()),
            }
        }
        // Every step of the way to a page is a page: each can be opened.
        for (path, name, _) in in_folder("pages") {
            if let Some((above, _)) = name.rsplit_once('/').filter(|(above, _)| !files.iter().any(|file| file.folder == "pages" && file.name == *above)) {
                problems.push(format!("{path}: no page above it: write {root}pages/{above}.md"));
            }
        }
        problems
    }

    /// The components on a page that would show nothing when there are no
    /// records, with no words for it. One line each.
    fn silent(&self, path: &str, page: &[Placed]) -> Vec<String> {
        let mut found = Vec::new();
        for one in everything(page) {
            let Some(shows) = one.shows.as_ref().filter(|_| one.elements.is_empty()) else { continue };
            let ships = self.records.iter().any(|(object, _)| *object == shows.object);
            let live = self.objects.iter().any(|object| object.name == shows.object && object.live);
            if !ships && !live {
                found.push(format!("{path}, line {}: nothing ships in `{}`, so say what shows then: `- empty: ...` inside", one.number, shows.object));
            }
        }
        found
    }
}

/// What a file may use where a line is.
struct Scope<'a> {
    contracts: &'a [Contract],
    /// What a component put there may use: every element, also in a reply.
    every: &'a [Contract],
    /// The components, on a page; none inside a component.
    components: &'a [Component],
    objects: &'a [Object],
    given: Record<'a>,
    /// Whether the lines are a chat's reply, where a button may say
    /// something back, and there is no record at all.
    reply: bool,
}

/// What `{title}` may name where a line is.
#[derive(Clone, Copy)]
enum Record<'a> {
    /// On a page: nothing, its words are written there.
    None,
    /// In a component read alone: any name, since the page says what it shows.
    Any,
    /// In a component showing this object's records.
    Of(&'a Object),
}

/// The name in a component's `{title}`, when that is all the words are.
fn value_in(words: &str) -> Option<&str> {
    words.strip_prefix('{')?.strip_suffix('}').filter(|name| !name.contains(['{', '}']))
}

/// Every name written in braces inside words: `Remove {name}?` has `name`.
pub fn values_in(words: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = words;
    while let Some((_, from_name)) = rest.split_once('{') {
        match from_name.split_once('}') {
            Some((name, after)) => {
                names.push(name);
                rest = after;
            }
            None => break,
        }
    }
    names
}

/// A name as a person reads it: `due-date` is `Due date`.
pub fn titled(name: &str) -> String {
    let words = name.replace('-', " ");
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// The name words give a value: `Due date` is `due-date`.
fn named(words: &str) -> String {
    words.trim().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-")
}

/// What a key names in its section: `home.its-runs` gives `its-runs`.
fn last_of(key: &str) -> &str {
    key.split_once('.').map_or(key, |(_, name)| name)
}

/// The problems found in one file, each with the file and the line.
struct Problems<'a> {
    file: &'a str,
    found: Vec<String>,
}

impl Problems<'_> {
    fn add(&mut self, number: usize, problem: impl std::fmt::Display) {
        self.found.push(format!("{}, line {number}: {problem}", self.file));
    }
}

/// Read a file: its outline, and what could not be read.
fn read<'a>(file: &'a str, name: &str, text: &str) -> (Outline, Problems<'a>) {
    let mut outline = outline::read(text);
    let mut problems = Problems { file, found: Vec::new() };
    if !is_name(name) {
        problems.add(1, "a file's name is lower-case letters, digits and dashes");
    }
    for (number, problem) in std::mem::take(&mut outline.problems) {
        problems.add(number, problem);
    }
    (outline, problems)
}

/// Read the element `name` from its file.
pub fn contract(file: &str, name: &str, text: &str) -> Result<Contract, Vec<String>> {
    let (outline, mut problems) = read(file, name, text);
    let mut contract = Contract { name: name.to_string(), about: outline.about, data: Vec::new(), looks: Vec::new(), sizes: Vec::new(), holds: Holds::Nothing, measures: Vec::new() };
    if contract.about.is_empty() {
        problems.add(1, "say what it is, in words, first");
    }
    // Every name it has means one thing, so a path needs no word for which.
    let mut names: Vec<&str> = Vec::new();
    for section in &outline.sections {
        if !["data", "looks", "sizes", "holds", "measures"].contains(&section.name.as_str()) {
            problems.add(section.number, format!("`## {}`: an element has data, looks, sizes, measures and what it holds; its colours are the theme's", section.name));
            continue;
        }
        for line in &section.lines {
            if let Some(inner) = line.inside.first() {
                problems.add(inner.number, "nothing sits inside another line here");
            }
            if !is_name(&line.key) || names.contains(&line.key.as_str()) {
                problems.add(line.number, format!("`{}`: one name, with no dot, used once in the file", line.key));
            }
            names.push(&line.key);
            if section.name == "holds" {
                if contract.holds != Holds::Nothing {
                    problems.add(line.number, "an element holds one kind of thing");
                }
                contract.holds = match (line.key.as_str(), line.value.as_deref()) {
                    ("elements", None) => Holds::Elements,
                    (_, Some("text")) => Holds::Parts { part: line.key.clone(), inside: Inside::Nothing },
                    (_, Some("text, elements")) => Holds::Parts { part: line.key.clone(), inside: Inside::Elements },
                    (_, Some("text, tool")) => Holds::Parts { part: line.key.clone(), inside: Inside::Tool },
                    _ => {
                        problems.add(line.number, format!("`{}`: write `- elements`, or a part's name with `text`, `text, elements` or `text, tool`", line.key));
                        Holds::Nothing
                    }
                };
                continue;
            }
            if section.name == "data" {
                match line.value.as_deref().and_then(Kind::read) {
                    Some(kind) => contract.data.push(Datum { name: line.key.clone(), kind }),
                    None => problems.add(line.number, format!("`{0}`: write `- {0}: text`, `text, optional`, `number`, `number, optional`, `yes or no`, `tool`, `object` or `value`", line.key)),
                }
                continue;
            }
            if section.name == "measures" {
                match measure(line) {
                    Ok(px) => contract.measures.push((line.key.clone(), px)),
                    Err(problem) => problems.add(line.number, problem),
                }
                continue;
            }
            if line.value.is_some() {
                problems.add(line.number, format!("`{}`: only its name", line.key));
            }
            if section.name == "looks" {
                contract.looks.push(line.key.clone());
                continue;
            }
            if !SIZES.contains(&line.key.as_str()) {
                problems.add(line.number, format!("`{}`: not a size ({})", line.key, SIZES.join(", ")));
            }
            contract.sizes.push(line.key.clone());
        }
    }
    if problems.found.is_empty() { Ok(contract) } else { Err(problems.found) }
}

/// A measure: a number of px, more than 0, at most 4000.
fn measure(line: &Line) -> Result<f32, String> {
    let px = line.value.as_deref().and_then(|px| px.parse::<f32>().ok()).filter(|px| *px > 0. && *px <= 4000.);
    px.ok_or_else(|| format!("`{0}`: write its px, `- {0}: 320`, at most 4000", line.key))
}

/// The elements whose data has an element's name: inside one, a line with
/// that name would mean two things. One line each.
pub fn clashes(contracts: &[Contract]) -> Vec<String> {
    let mut found = Vec::new();
    for contract in contracts.iter().filter(|contract| contract.holds == Holds::Elements) {
        for datum in contract.data.iter().filter(|datum| contracts.iter().any(|other| other.name == datum.name)) {
            found.push(format!("ui/elements/{}.md: `{}` is an element, and {0} holds elements: another name", contract.name, datum.name));
        }
    }
    found
}

/// Read the object `name` from its file in `ui/objects/`.
pub fn object(file: &str, name: &str, text: &str, words: &Words) -> Result<Object, Vec<String>> {
    let (mut outline, mut problems) = read(file, name, text);
    worded(&mut outline, words, &mut problems);
    let mut object = Object { name: name.to_string(), about: outline.about.clone(), values: Vec::new(), live: false, one: false };
    if object.about.is_empty() {
        problems.add(1, "say what it is, in words, first");
    }
    for section in &outline.sections {
        match section.name.as_str() {
            "data" => section.lines.iter().for_each(|line| {
                let Some(kind) = line.value.as_deref().and_then(ValueKind::read) else {
                    problems.add(line.number, format!("`{0}`: write `- {0}: ` and one of {VALUE_KINDS}", line.key));
                    return;
                };
                if line.key == "id" {
                    problems.add(line.number, "every record has an `id`: another name");
                }
                if !is_name(&line.key) || object.value(&line.key).is_some() {
                    problems.add(line.number, format!("`{}`: one name, with no dot, used once in the file", line.key));
                }
                let mut hint = None;
                for inner in &line.inside {
                    match (inner.key.as_str(), &inner.value, inner.inside.as_slice()) {
                        ("hint", Some(words), []) if hint.is_none() => hint = Some(words.clone()),
                        _ => problems.add(inner.number, format!("inside `{}` goes only `- hint: ...`, once", line.key)),
                    }
                }
                object.values.push(Value { name: line.key.clone(), kind, hint });
            }),
            "source" => match section.lines.as_slice() {
                [line] if line.key == "app" && matches!(line.value.as_deref(), None | Some("one")) && line.inside.is_empty() => {
                    object.live = true;
                    object.one = line.value.is_some();
                }
                _ => problems.add(section.number, "`## source` says only `- app`, or `- app: one` when it has one record: the app fills it. Left out, it is what is saved"),
            },
            other => problems.add(section.number, format!("`## {other}`: an object has data, and maybe a source")),
        }
    }
    for value in &object.values {
        let ValueKind::Days(days) = &value.kind else { continue };
        let is_one = |name: &str, fits: fn(&ValueKind) -> bool| object.value(name).is_some_and(|value| fits(&value.kind));
        if !is_one(&days.date, |kind| matches!(kind, ValueKind::Date | ValueKind::OptionalDate)) {
            problems.add(1, format!("`{}`: `{}` is not a `date` of this object", value.name, days.date));
        }
        if let Some(plus) = days.plus.as_ref().filter(|plus| !is_one(plus, |kind| matches!(kind, ValueKind::Number | ValueKind::OptionalNumber | ValueKind::NumberOr(_)))) {
            problems.add(1, format!("`{}`: `{plus}` is not a `number` of this object", value.name));
        }
    }
    if object.values.is_empty() && problems.found.is_empty() {
        problems.add(1, "it holds nothing: add `## data`");
    }
    if problems.found.is_empty() { Ok(object) } else { Err(problems.found) }
}

/// Read the component `name` from its file. What it shows is the page's to
/// say, so a record's words are only looked up when a page shows it.
pub fn component(file: &str, name: &str, text: &str, contracts: &[Contract], words: &Words) -> Result<Component, Vec<String>> {
    let (mut outline, mut problems) = read(file, name, text);
    worded(&mut outline, words, &mut problems);
    if contracts.iter().any(|contract| contract.name == name) {
        problems.add(1, format!("`{name}` is an element already: another name"));
    }
    if outline.about.is_empty() {
        problems.add(1, "say what it is, in words, first");
    }
    let mut component = Component { name: name.to_string(), about: outline.about, file: file.to_string(), lines: Vec::new(), layout: Vec::new() };
    for section in outline.sections {
        if section.name != "layout" {
            problems.add(section.number, format!("`## {}`: a component has only `## layout`; the page says what it shows", section.name));
            continue;
        }
        let scope = Scope { contracts, every: contracts, components: &[], objects: &[], given: Record::Any, reply: false };
        component.layout = elements(&section.lines, "{at}", "", &scope, &mut problems);
        component.lines = section.lines;
    }
    if component.layout.is_empty() && problems.found.is_empty() {
        problems.add(1, "it shows nothing: add `## layout`");
    }
    if problems.found.is_empty() { Ok(component) } else { Err(problems.found) }
}

/// Read one shipped record from its file: its values, by name.
pub fn record(file: &str, name: &str, text: &str) -> Result<Vec<(String, String)>, Vec<String>> {
    let (outline, mut problems) = read(file, name, text);
    let mut values = Vec::new();
    for section in &outline.sections {
        if section.name != "data" {
            problems.add(section.number, format!("`## {}`: a record has only data", section.name));
        }
        for line in &section.lines {
            match &line.value {
                Some(words) if line.inside.is_empty() => values.push((line.key.clone(), words.clone())),
                _ => problems.add(line.number, format!("`{0}`: write `- {0}: ...`", line.key)),
            }
        }
    }
    if problems.found.is_empty() { Ok(values) } else { Err(problems.found) }
}

/// A theme's `components.md`: in `## looks`, each element and the look it
/// takes in that theme when a page names none (or names its first).
pub fn looks(file: &str, text: &str, contracts: &[Contract]) -> Result<Vec<(String, String)>, Vec<String>> {
    let (outline, mut problems) = read(file, "components", text);
    let mut looks: Vec<(String, String)> = Vec::new();
    for section in &outline.sections {
        if section.name == "measures" {
            continue;
        }
        if section.name != "looks" {
            problems.add(section.number, format!("`## {}`: a theme's components say only their looks and measures", section.name));
            continue;
        }
        for line in &section.lines {
            let Some(contract) = contracts.iter().find(|contract| contract.name == line.key) else {
                problems.add(line.number, format!("`{}`: not an element", line.key));
                continue;
            };
            match &line.value {
                Some(look) if contract.looks.contains(look) => {
                    if looks.iter().any(|(element, _)| *element == line.key) {
                        problems.add(line.number, format!("`{}` is here twice", line.key));
                    }
                    looks.push((line.key.clone(), look.clone()));
                }
                _ if contract.looks.is_empty() => problems.add(line.number, format!("`{}` has no looks", line.key)),
                _ => problems.add(line.number, format!("`{}`: write one of its looks ({})", line.key, contract.looks.join(", "))),
            }
        }
    }
    if problems.found.is_empty() { Ok(looks) } else { Err(problems.found) }
}

/// A theme's `components.md`: in `## measures`, each measure it changes, as
/// `- grid.tile: 160`: the element, the measure's name, and its px.
pub fn measures(file: &str, text: &str, contracts: &[Contract]) -> Result<Vec<(String, String, f32)>, Vec<String>> {
    let (outline, mut problems) = read(file, "components", text);
    let mut measures: Vec<(String, String, f32)> = Vec::new();
    for line in outline.sections.iter().filter(|section| section.name == "measures").flat_map(|section| &section.lines) {
        let (element, name) = line.key.split_once('.').unwrap_or((&line.key, ""));
        let known = contracts.iter().any(|contract| contract.name == element && contract.measures.iter().any(|(known, _)| known == name));
        if !known {
            problems.add(line.number, format!("`{}`: not a measure an element has; write `element.measure`", line.key));
            continue;
        }
        if measures.iter().any(|(of, known, _)| of == element && known == name) {
            problems.add(line.number, format!("`{}` is here twice", line.key));
        }
        match measure(line) {
            Ok(px) => measures.push((element.to_string(), name.to_string(), px)),
            Err(problem) => problems.add(line.number, problem),
        }
    }
    if problems.found.is_empty() { Ok(measures) } else { Err(problems.found) }
}

/// The app's own words in one language, from its file in `ui/words/`.
#[derive(Clone, Debug, PartialEq)]
pub struct Language {
    /// The file's name: `en`.
    pub code: String,
    /// What its speakers call it, the file's first line: `English`.
    pub name: String,
    pub words: Vec<Worded>,
}

/// One word of a language's file: its key, `chat.send`, the words, and the
/// line they are on.
#[derive(Clone, Debug, PartialEq)]
pub struct Worded {
    pub key: String,
    pub words: String,
    pub number: usize,
}

impl Language {
    /// What it says under `key`.
    pub fn say(&self, key: &str) -> Option<&str> {
        self.words.iter().find(|one| one.key == key).map(|one| one.words.as_str())
    }

    /// Its words, for the files that point at them.
    pub fn for_files(&self) -> Words {
        self.words.iter().map(|one| (one.key.clone(), one.words.clone())).collect()
    }
}

/// Read a file of words, and say what is wrong with it: a line with a
/// mistake is left out, and the others hold.
pub fn language(file: &str, code: &str, text: &str) -> (Language, Vec<String>) {
    let (outline, mut problems) = read(file, code, text);
    let mut language = Language { code: code.to_string(), name: outline.about.clone(), words: Vec::new() };
    for section in &outline.sections {
        for line in &section.lines {
            let key = format!("{}.{}", section.name, line.key);
            if !is_name(&section.name) || !is_name(&line.key) || language.say(&key).is_some() {
                problems.add(line.number, format!("`{key}`: one name, with no dot, used once in its section"));
                continue;
            }
            match &line.value {
                Some(words) if line.inside.is_empty() => language.words.push(Worded { key, words: words.clone(), number: line.number }),
                _ => problems.add(line.number, format!("`{0}`: write `- {0}: ...`", line.key)),
            }
        }
    }
    (language, problems.found)
}

/// Why `one`, a word of `file`, cannot stand for what the app says under
/// the same key (`ours`), or `None`: there is such a word, and both fill in
/// the same `{places}`.
pub fn misfit(file: &str, one: &Worded, ours: Option<&str>) -> Option<String> {
    let at = format!("{file}, line {}: `{}`", one.number, one.key);
    match ours {
        None => Some(format!("{at}: no word of the app has this key")),
        Some(ours) if places(ours) != places(&one.words) => {
            let listed = |words: &str| places(words).iter().map(|place| format!("{{{place}}}")).collect::<Vec<_>>().join(", ");
            let listed = |words: &str| Some(listed(words)).filter(|places| !places.is_empty()).unwrap_or("nothing".to_string());
            Some(format!("{at} fills in {}; it must fill in {}", listed(&one.words), listed(ours)))
        }
        Some(_) => None,
    }
}

/// What is wrong with `other` beside `first`: every language says the same
/// things, in the same order, each with the same `{places}` to fill in.
pub fn untranslated(first: &Language, other: &Language) -> Vec<String> {
    let at = format!("ui/words/{}.md", other.code);
    let misfits = other.words.iter().filter_map(|one| misfit(&at, one, first.say(&one.key)));
    misfits.chain(first.words.iter().filter(|one| other.say(&one.key).is_none()).map(|one| format!("{at}: no `{}`", one.key))).collect()
}

/// The names in braces in `words`, in name order.
fn places(words: &str) -> Vec<&str> {
    let mut names: Vec<&str> = words.split('{').skip(1).filter_map(|rest| rest.split_once('}').map(|(name, _)| name)).collect();
    names.sort_unstable();
    names
}

/// The Rust for the languages, all checked: the words of each, and a name
/// for every word, so code that asks for one there is not does not compile.
/// The first of `languages` is the one the app speaks until another is picked.
pub fn words_code(languages: &[Language]) -> String {
    let first = &languages[0];
    let mut out = String::from("/// The languages the app's own words are in (`ui/words/`): code, own name, and each word.\npub const LANGUAGES: &[Language] = &[\n");
    for language in languages {
        let words: Vec<&str> = first.words.iter().map(|one| language.say(&one.key).unwrap_or_default()).collect();
        writeln!(out, "    Language {{ code: {:?}, name: {:?}, words: &{words:?} }},", language.code, language.name).unwrap();
    }
    let keys: Vec<&str> = first.words.iter().map(|one| one.key.as_str()).collect();
    write!(out, "];\n\n/// The key of each word, in the same order.\nconst WORD_KEYS: &[&str] = &{keys:?};\n").unwrap();
    out.push_str("\n/// Every word of the app's own, as `ui/words/` names it.\npub mod word {\n");
    for (at, one) in first.words.iter().enumerate() {
        writeln!(out, "    /// {}\n    pub const {}: super::Word = super::Word({at});", one.words, constant(&one.key)).unwrap();
    }
    out.push_str("}\n\n");
    out
}

/// A name as a Rust constant: `chat.about-tools` gives `CHAT_ABOUT_TOOLS`.
fn constant(name: &str) -> String {
    name.to_uppercase().replace(['-', '.'], "_")
}

/// What is wrong with a record that ships of `object`, in the folder `at`:
/// there is such an object, the app does not fill it, and the record gives
/// what it needs and nothing else.
pub fn record_problems(at: &str, object: &str, (id, values): &Shipped, objects: &[Object]) -> Vec<String> {
    let Some(of) = objects.iter().find(|known| known.name == object) else {
        return vec![format!("{at}: there is no object `{object}`")];
    };
    if of.live {
        return vec![format!("{at}: the app fills `{object}` while it runs, so nothing ships in it")];
    }
    let unknown = values.iter().filter(|(name, _)| of.value(name).is_none()).map(|(name, _)| format!("{at}/{id}.md: no `{name}` there"));
    let given = |needed: &Value| values.iter().any(|(name, _)| *name == needed.name);
    let missing = of.values.iter().filter(|value| value.kind.needed() && !given(value)).map(|value| format!("{at}/{id}.md: needs `{}`", value.name));
    let unfit = values.iter().filter_map(|(name, words)| of.value(name)?.kind.kept(words).err().map(|why| format!("{at}/{id}.md: `{name}`: {why}")));
    unknown.chain(missing).chain(unfit).collect()
}

/// Read the page `name` from its file. It may use every element, component
/// and object in `ui`.
pub fn page(file: &str, name: &str, text: &str, ui: &Ui) -> Result<Vec<Placed>, Vec<String>> {
    let (mut outline, mut problems) = read(file, last(name), text);
    worded(&mut outline, &ui.words, &mut problems);
    let mut page = Vec::new();
    let scope = Scope { contracts: &ui.contracts, every: &ui.contracts, components: &ui.components, objects: &ui.objects, given: Record::None, reply: false };
    for section in &outline.sections {
        // Read by `api`.
        if section.name == API {
            continue;
        }
        if !REGIONS.contains(&section.name.as_str()) {
            problems.add(section.number, format!("`## {}`: not a region ({}), or `## {API}`", section.name, REGIONS.join(", ")));
            continue;
        }
        page.extend(elements(&section.lines, &format!("{name}/{}", section.name), &section.name, &scope, &mut problems));
    }
    if problems.found.is_empty() { Ok(page) } else { Err(problems.found) }
}

/// A page's own name, without the pages above it: `general` for
/// `settings/general`.
pub fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// The section of a page that names its routes.
pub const API: &str = "api";

/// The routes the page `name` names in `## api`: each `- route-name: tool`,
/// with what it fixes inside, `- argument: words`. Whether there is such a
/// tool, and what it takes, the app says: the build does not know the tools.
pub fn api(file: &str, name: &str, text: &str) -> Result<Vec<Route>, Vec<String>> {
    let (outline, mut problems) = read(file, last(name), text);
    let mut routes: Vec<Route> = Vec::new();
    let scope = Scope { contracts: &[], every: &[], components: &[], objects: &[], given: Record::None, reply: false };
    for line in outline.sections.iter().filter(|section| section.name == API).flat_map(|section| &section.lines) {
        if !is_name(&line.key) {
            problems.add(line.number, format!("`{}`: a route's name is lower-case words with dashes between", line.key));
        }
        if routes.iter().any(|route| route.name == line.key) {
            problems.add(line.number, format!("`{}` is named twice", line.key));
        }
        let Some(call) = called(line, &scope, &mut problems) else { continue };
        if call.tool.contains('/') {
            problems.add(line.number, format!("`{}`: a route names one of the app's tools, not another route", call.tool));
        }
        routes.push(Route { name: line.key.clone(), call });
    }
    if problems.found.is_empty() { Ok(routes) } else { Err(problems.found) }
}

/// The elements on `lines`, each with what it holds. `within` is the id of
/// what they sit in, which their own ids start with.
fn elements(lines: &[Line], within: &str, region: &str, scope: &Scope, problems: &mut Problems) -> Vec<Placed> {
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        // `button.quiet.small`: the element, then what it asks of it.
        let mut path = line.key.split('.');
        let element = path.next().unwrap_or_default();
        if let Some(component) = scope.components.iter().find(|component| component.name == line.key) {
            found.extend(records(line, &format!("{within}/{}", index + 1), region, component, scope, problems));
            continue;
        }
        let Some(contract) = scope.contracts.iter().find(|contract| contract.name == element) else {
            let mut names: Vec<&str> = scope.contracts.iter().map(|contract| contract.name.as_str()).collect();
            names.extend(scope.components.iter().map(|component| component.name.as_str()));
            problems.add(line.number, format!("`{element}`: not an element ({})", names.join(", ")));
            continue;
        };
        let mut placed = Placed {
            id: format!("{within}/{}", index + 1),
            region: region.to_string(),
            element: contract.name.clone(),
            look: contract.looks.first().cloned(),
            size: contract.sizes.first().cloned(),
            number: line.number,
            ..Placed::default()
        };
        choose(&mut placed, path.collect(), contract, line.number, problems);
        // The lines inside: the data they name, and the rest, which is held.
        let (data, held): (Vec<&Line>, Vec<&Line>) =
            line.inside.iter().partition(|inner| contract.data.iter().any(|datum| datum.name == inner.key));
        fill(&mut placed, line, &data, contract, scope, problems);
        let form = contract.data.first().is_some_and(|first| first.kind == Kind::Object);
        match form && filled(line, scope) {
            true => placed.fills = fills(line, &held, contract, scope, problems),
            false => hold(&mut placed, line, &held, contract, scope, problems),
        }
        if contract.data.first().is_some_and(|first| first.kind == Kind::Value) {
            placed.fills = line.value.as_deref().and_then(|written| one_value(written, line.number, scope, problems));
        }
        if form && !filled(line, scope) && !placed.data.is_empty() {
            problems.add(line.number, format!("it keeps nothing, so it has no button: say what it fills in, `- {element}: some-object`"));
        }
        if element == CHART && !placed.parts.is_empty() {
            problems.found.extend(chart_problem(&placed).map(|why| format!("{}, line {}: {why}", problems.file, line.number)));
        }
        // What it held would be there once for each, under the same id.
        let listed = match scope.given {
            Record::Of(object) => line.value.as_deref().and_then(value_in).and_then(|name| object.value(name)).is_some_and(|value| value.kind == ValueKind::List),
            _ => false,
        };
        if listed && !held.is_empty() {
            problems.add(line.number, format!("`{}` comes once for each, so it holds nothing", line.key));
        }
        found.push(placed);
    }
    found
}

/// The element whose rows are numbers.
const CHART: &str = "chart";

/// Why a chart's rows cannot be drawn. A count is a number, whatever it comes to.
fn chart_problem(placed: &Placed) -> Option<String> {
    let plain = |words: &str| placed.counts.iter().fold(words.to_string(), |words, (count, _)| words.replace(&format!("{{{count}}}"), "0"));
    let rows: Vec<String> = placed.parts.iter().map(|row| plain(&row.words)).collect();
    // (A count that is wrong is said by itself.)
    if rows.iter().any(|row| values_in(row).iter().any(|name| name.starts_with(COUNT))) {
        return None;
    }
    let columns = placed.data.first().map(|(_, words)| words.as_str()).unwrap_or_default();
    Chart::read(columns, rows.iter().map(String::as_str)).err()
}

/// A component on a page: one per record of the object its line names, and
/// the `empty` inside it when there are none. `order` says how they stand,
/// and `only` which of them do.
fn records(line: &Line, id: &str, region: &str, component: &Component, scope: &Scope, problems: &mut Problems) -> Option<Placed> {
    let object = match object_named(line.value.as_deref(), scope) {
        Ok(object) => object,
        Err(names) => {
            let found = line.value.as_deref().map(|found| format!("`{found}` is not an object: ")).unwrap_or_default();
            problems.add(line.number, format!("{found}say what it shows, `- {}: ...` ({names})", component.name));
            return None;
        }
    };
    let (mut order, mut only, mut inside) = (None, Vec::new(), Vec::new());
    for inner in &line.inside {
        let written = inner.value.as_deref().unwrap_or_default();
        match inner.key.as_str() {
            "empty" => {
                inside.push(inner.clone());
                continue;
            }
            ORDER if order.is_some() => problems.add(inner.number, format!("`{ORDER}` is given twice")),
            ORDER => {
                order = Order::read(written, object);
                if order.is_none() {
                    let first = &object.values[0].name;
                    problems.add(inner.number, format!("`- {ORDER}: {written}`: write `newest first`, `oldest first`, or one of {}'s values, `{first}` or `{first}, highest first` ({}); left out, they stand as they were added", object.name, object.names()));
                    return None;
                }
            }
            ONLY => match Only::read(written, object) {
                Ok(one) => only.push(one),
                Err(problem) => problems.add(inner.number, format!("`- {ONLY}`: {problem}")),
            },
            other => problems.add(inner.number, format!("`{other}` cannot be said of a list. Inside {} go only `- empty: ...`, for when there are none; `- {ORDER}: ...`, which is `newest first`, `oldest first` or a value's name; and `- {ONLY}: some-value = words`, once for each thing that must be so. Groups, a search and pages of a list are not possible; for a group, write a heading and the list again with `{ONLY}`", component.name)),
        }
        if let Some(deeper) = inner.inside.first() {
            problems.add(deeper.number, format!("nothing sits inside `{}`", inner.key));
        }
    }
    // Its layout, read for what this page shows in it.
    let mut its = Problems { file: &component.file, found: Vec::new() };
    let shown = Scope { contracts: scope.every, every: scope.every, components: &[], objects: scope.objects, given: Record::Of(object), reply: false };
    let layout = elements(&component.lines, "{at}", "", &shown, &mut its);
    for problem in its.found {
        problems.add(line.number, format!("{} cannot show {}: {problem}", component.name, object.name));
    }
    Some(Placed {
        id: id.to_string(),
        region: region.to_string(),
        element: component.name.clone(),
        elements: elements(&inside, &format!("{id}/empty"), region, scope, problems),
        shows: Some(Shows { object: object.name.clone(), values: object.values.clone(), order: order.unwrap_or_default(), only, layout }),
        number: line.number,
        ..Placed::default()
    })
}

/// What a page says of a list, beside what shows when it is empty.
const ORDER: &str = "order";
const ONLY: &str = "only";

/// The object named `name`, or the names there are.
fn object_named<'a>(name: Option<&str>, scope: &Scope<'a>) -> Result<&'a Object, String> {
    let names = || scope.objects.iter().map(|object| object.name.as_str()).collect::<Vec<_>>().join(", ");
    scope.objects.iter().find(|object| Some(object.name.as_str()) == name).ok_or_else(names)
}

/// Whether the form on `line` fills something in: an object it names, or,
/// in a component, the record shown. Else its fields are as written.
fn filled(line: &Line, scope: &Scope) -> bool {
    line.value.is_some() || !matches!(scope.given, Record::None)
}

/// What the form on `line` fills in: on a page the object it names, a new
/// record of it; in a component the record shown. `held` are the fields it
/// shows, each a value's name; none written, every value has one.
fn fills(line: &Line, held: &[&Line], contract: &Contract, scope: &Scope, problems: &mut Problems) -> Option<Fills> {
    let part = match &contract.holds {
        Holds::Parts { part, .. } => part.as_str(),
        _ => "field",
    };
    for inner in held {
        if inner.key != part || inner.value.is_none() {
            problems.add(inner.number, format!("inside {0} go `- {part}: Name`, one for each value it asks for, and `- button: ...`", contract.name));
        } else if let Some(deeper) = inner.inside.first() {
            problems.add(deeper.number, "nothing sits inside: the object says how it is asked for");
        }
    }
    let changes = !matches!(scope.given, Record::None);
    let object = match (scope.given, line.value.as_deref()) {
        (Record::Any | Record::Of(_), Some(_)) => {
            problems.add(line.number, format!("in a component a {0} changes the record shown: write only `- {0}`", contract.name));
            return None;
        }
        // What is shown is not known yet.
        (Record::Any, None) => return None,
        (Record::Of(object), None) => object,
        (Record::None, name) => match object_named(name, scope) {
            Ok(object) => object,
            Err(names) => {
                problems.add(line.number, format!("`{}` is not an object ({names})", name.unwrap_or_default()));
                return None;
            }
        },
    };
    let field = |words: String, value: &Value| field(words, value, scope);
    let mut fields: Vec<Field> = Vec::new();
    for inner in held.iter().filter(|inner| inner.key == part) {
        let Some(words) = &inner.value else { continue };
        // The words a field shows name its value; pointed at by a key, the
        // key does, so they may be in any language: `{model-form.name}`.
        let named = inner.word.as_deref().map_or_else(|| named(words), |key| last_of(key).to_string());
        match object.value(&named) {
            Some(value) if value.kind.is_counted() => problems.add(inner.number, format!("`{words}`: the app counts it, so a form does not ask for it")),
            Some(value) if fields.iter().any(|field| field.value.name == value.name) => problems.add(inner.number, format!("`{words}` is here twice")),
            Some(value) => fields.push(field(words.clone(), value)),
            None => problems.add(inner.number, format!("`{words}`: {} has no `{named}` ({})", object.name, object.names())),
        }
    }
    if held.is_empty() {
        fields = object.values.iter().filter(|value| !value.kind.is_counted()).map(|value| field(titled(&value.name), value)).collect();
    }
    let rest: Vec<&Value> = object.values.iter().filter(|value| !value.kind.is_counted() && !fields.iter().any(|field| field.value.name == value.name)).collect();
    if let Some(missing) = rest.iter().find(|value| value.kind.needed() && !object.live && !changes) {
        problems.add(line.number, format!("{} needs `{}`: add `- {part}: {}`", object.name, missing.name, titled(&missing.name)));
    }
    Some(Fills { object: object.name.clone(), live: object.live, changes, fields, rest: rest.iter().map(|value| value.name.clone()).collect() })
}

/// A value as it is asked for: picked from what it offers, or typed.
fn field(words: String, value: &Value, scope: &Scope) -> Field {
    let offers = match &value.kind {
        ValueKind::OneOf(other) => scope.objects.iter().find(|object| object.name == *other).map(|other| (other.name.clone(), other.values[0].name.clone())),
        _ => None,
    };
    Field { words, value: value.clone(), offers }
}

/// The one value `written` names, `preferences.theme`: a form of one field.
/// On a page it changes the only record of an object; in a component, the
/// record shown, so it names the object the component shows.
fn one_value(written: &str, number: usize, scope: &Scope, problems: &mut Problems) -> Option<Fills> {
    let (name, value) = written.split_once('.').unwrap_or((written, ""));
    let object = match scope.given {
        // What is shown is not known yet.
        Record::Any => return None,
        Record::Of(shown) if shown.name == name => shown,
        Record::Of(shown) => {
            problems.add(number, format!("in a component it changes the record shown: write `{}.` and one of its values", shown.name));
            return None;
        }
        Record::None => match object_named(Some(name), scope) {
            Ok(object) if object.one => object,
            Ok(_) => {
                problems.add(number, format!("`{name}` has many records, so this does not say which: show them in a component, with `- change: {name}.` and one of its values in it"));
                return None;
            }
            Err(names) => {
                problems.add(number, format!("`{name}` is not an object ({names})"));
                return None;
            }
        },
    };
    let shown = !matches!(scope.given, Record::None);
    let Some(value) = object.value(value) else {
        problems.add(number, format!("`{written}`: write `{name}.` and one of its values ({})", object.names()));
        return None;
    };
    let rest = object.values.iter().filter(|other| other.name != value.name).map(|other| other.name.clone()).collect();
    Some(Fills { object: object.name.clone(), live: object.live, changes: shown, fields: vec![field(titled(&value.name), value, scope)], rest })
}

/// Give a placed element what it holds: the lines inside its own that are
/// not its data.
fn hold(placed: &mut Placed, line: &Line, held: &[&Line], contract: &Contract, scope: &Scope, problems: &mut Problems) {
    let takes: Vec<&str> = contract.data.iter().skip(1).map(|datum| datum.name.as_str()).collect();
    let refuse = |inner: &Line, also: &str, problems: &mut Problems| {
        let takes: Vec<&str> = takes.iter().copied().chain((!also.is_empty()).then_some(also)).collect();
        let takes = if takes.is_empty() { "nothing".to_string() } else { takes.join(", ") };
        problems.add(
            inner.number,
            format!("{} takes no `{}` inside it ({takes}); a colour or a measure is changed in the theme, for every {0}", contract.name, inner.key),
        );
    };
    let is_element = |inner: &Line| {
        scope.contracts.iter().any(|contract| Some(contract.name.as_str()) == inner.key.split('.').next())
            || scope.components.iter().any(|component| component.name == inner.key)
    };
    match &contract.holds {
        Holds::Nothing => held.iter().for_each(|inner| refuse(inner, "", problems)),
        Holds::Elements => {
            for (index, inner) in held.iter().enumerate() {
                // (In a reply the next step says it is no element, and names those there are.)
                if !scope.reply && !is_element(inner) {
                    refuse(inner, "any element", problems);
                    continue;
                }
                let within = format!("{}/{}", placed.id, index + 1);
                placed.elements.extend(elements(std::slice::from_ref(*inner), &within, &placed.region, scope, problems));
            }
        }
        Holds::Parts { part, inside } => {
            for inner in held {
                if inner.key != *part {
                    refuse(inner, part, problems);
                    continue;
                }
                let Some(words) = &inner.value else {
                    problems.add(inner.number, format!("`{part}` needs its words: `- {part}: ...`"));
                    continue;
                };
                if !counts(words, placed, inner.number, scope, problems) && words.starts_with('{') {
                    problems.add(inner.number, format!("{words}: a `{part}`'s words are written here"));
                }
                let mut made = PlacedPart { words: words.clone(), call: None, elements: Vec::new() };
                match (inside, inner.inside.as_slice()) {
                    (_, []) => {}
                    (Inside::Elements, lines) => {
                        let within = format!("{}/{}", placed.id, placed.parts.len() + 1);
                        made.elements = elements(lines, &within, &placed.region, scope, problems);
                    }
                    (Inside::Tool, [line]) if line.key == "call" => made.call = called(line, scope, problems),
                    (Inside::Tool, [line, ..]) => problems.add(line.number, format!("inside `{part}` goes one line, `- call: ...`")),
                    (Inside::Nothing, [line, ..]) => problems.add(line.number, format!("nothing sits inside `{part}`")),
                }
                placed.parts.push(made);
            }
            if placed.parts.is_empty() {
                problems.add(line.number, format!("{} needs a `{part}` inside it", contract.name));
            }
        }
    }
}

/// Give a placed element what its path asks for: a look, then a size.
fn choose(placed: &mut Placed, mut path: Vec<&str>, contract: &Contract, number: usize, problems: &mut Problems) {
    if path.first().is_some_and(|word| contract.looks.iter().any(|look| look == word)) {
        placed.look = Some(path.remove(0).to_string());
    }
    if path.first().is_some_and(|word| contract.sizes.iter().any(|size| size == word)) {
        placed.size = Some(path.remove(0).to_string());
    }
    if let Some(word) = path.first() {
        let mut has: Vec<&str> = contract.looks.iter().map(String::as_str).collect();
        has.extend(contract.sizes.iter().map(String::as_str));
        problems.add(number, format!("{} has no `{word}` there (a look, then a size: {})", contract.name, has.join(", ")));
    }
}

/// Give a placed element its data: the words on its line, which are the
/// first value it takes, and the lines `inside` it that name the others.
fn fill(placed: &mut Placed, line: &Line, inside: &[&Line], contract: &Contract, scope: &Scope, problems: &mut Problems) {
    let first = contract.data.first();
    let mut given: Vec<(&Datum, &str, usize)> = Vec::new();
    match (first, &line.value) {
        (Some(first), Some(words)) => given.push((first, words, line.number)),
        (Some(first), None) if !first.kind.optional() => {
            problems.add(line.number, format!("{} needs its {}: `- {0}: ...`", contract.name, first.name));
        }
        (None, Some(_)) => problems.add(line.number, format!("{} takes no words", contract.name)),
        _ => {}
    }
    for inner in inside {
        let Some(datum) = contract.data.iter().find(|datum| datum.name == inner.key) else {
            continue;
        };
        if datum.kind == Kind::Tool {
            if placed.calls.iter().any(|(name, _)| *name == datum.name) {
                problems.add(inner.number, format!("`{}` is given twice", datum.name));
            }
            placed.calls.extend(called(inner, scope, problems).map(|called| (datum.name.clone(), called)));
            continue;
        }
        if let Some(deeper) = inner.inside.first() {
            problems.add(deeper.number, format!("nothing sits inside `{}`", inner.key));
        }
        if first == Some(datum) {
            problems.add(inner.number, format!("the words on {}'s own line are its {}", contract.name, datum.name));
            continue;
        }
        match &inner.value {
            Some(value) => given.push((datum, value, inner.number)),
            None => problems.add(inner.number, format!("`{}` needs a value", inner.key)),
        }
    }
    for (datum, value, number) in given {
        // Read by `fills`.
        if matches!(datum.kind, Kind::Object | Kind::Value) {
            continue;
        }
        if datum.name == SAY && !scope.reply {
            problems.add(number, format!("`{SAY}` is for a button in a chat's reply: a page has nobody to say it to"));
        }
        if matches!(datum.kind, Kind::Text | Kind::OptionalText) && counts(value, placed, number, scope, problems) {
            // Checked with it: on a page the rest is letters.
        } else if scope.reply && matches!(datum.kind, Kind::Text | Kind::OptionalText) {
            // Nothing is filled in here: a brace is a letter, and `reply`
            // looks up what a `say` names once every control is read.
        } else if value_in(value).is_some() || (value.starts_with('{') && values_in(value).is_empty()) {
            if let Err(problem) = takes(value, datum, scope) {
                problems.add(number, problem);
            }
        } else if !matches!(scope.given, Record::None) && !values_in(value).is_empty() {
            // Words with values inside them (`Remove {name}?`): each name
            // is checked as it would be alone. On a page there is no
            // record, and a brace is only a letter.
            for name in values_in(value) {
                if let Err(problem) = takes(&format!("{{{name}}}"), datum, scope) {
                    problems.add(number, problem);
                }
            }
        } else if matches!(datum.kind, Kind::Number | Kind::OptionalNumber) && !value.parse::<f32>().is_ok_and(f32::is_finite) {
            problems.add(number, format!("`{value}`: {} is a number", datum.name));
        } else if datum.kind == Kind::YesNo && !["yes", "no"].contains(&value) {
            problems.add(number, format!("`{value}`: {} is yes or no", datum.name));
        }
        if placed.data.iter().any(|(name, _)| *name == datum.name) {
            problems.add(number, format!("`{}` is given twice", datum.name));
        }
        placed.data.push((datum.name.clone(), value.to_string()));
    }
    if let Err(problem) = in_range(placed, contract) {
        problems.add(line.number, problem);
    }
    for datum in contract.data.iter().skip(1) {
        if !datum.kind.optional() && !placed.data.iter().any(|(name, _)| *name == datum.name) {
            problems.add(line.number, format!("{} needs `{}`", contract.name, datum.name));
        }
    }
}

/// Whether an element's `min`, `max`, `step` and `value` go together, or
/// why not. One left out is what the element's file says it is then.
fn in_range(placed: &Placed, contract: &Contract) -> Result<(), String> {
    if !contract.data.iter().any(|datum| datum.name == "min") {
        return Ok(());
    }
    let number = |name: &str| placed.data.iter().find(|(datum, _)| datum == name).and_then(|(_, value)| value.parse::<f32>().ok());
    let (min, max) = (number("min").unwrap_or(0.), number("max").unwrap_or(100.));
    if min >= max {
        return Err(format!("{}: min is {min} and max is {max}: max must be the larger", placed.element));
    }
    match number("value") {
        Some(value) if !(min..=max).contains(&value) => Err(format!("{}: value is {value}, which is not from {min} to {max}", placed.element)),
        _ => Ok(()),
    }
}

/// Whether a value may be `words`, a name in braces, or why not.
fn takes(words: &str, datum: &Datum, scope: &Scope) -> Result<(), String> {
    match scope.given {
        Record::None => return Err(format!("{words}: a page's words are written here; a component shows a record's, `- some-card: some-object`, and a page counts them, `{{count some-object}}`")),
        // (Every record has an id, which no object lists: it is words too.)
        Record::Of(object) if value_in(words).is_none_or(|name| name != "id" && object.value(name).is_none()) => {
            return Err(format!("{words}: {} has only {}", object.name, object.names()));
        }
        _ if value_in(words).is_none() => return Err(format!("{words}: write a value's name in braces, `{{title}}`")),
        _ => {}
    }
    if !matches!(datum.kind, Kind::Text | Kind::OptionalText) {
        let object = if let Record::Of(object) = scope.given { &object.name } else { "some-object" };
        let instead = value_in(words).filter(|name| *name != "id").map(|name| format!(", so no value goes there; to show it and change it write `- change: {object}.{name}`, and its kind makes the control"));
        return Err(format!("{words}: {} is not words{}", datum.name, instead.unwrap_or_default()));
    }
    Ok(())
}

/// What a button in a chat's reply says back when it is pressed.
pub const SAY: &str = "say";

/// What a component's button calls to take away the record it shows.
const REMOVE: &str = "remove";

/// The call a `- call: some-tool` line makes: the tool, and what it is
/// called with, the lines inside. Whether there is such a tool, and what it
/// takes, the app's tests say: the build does not know the tools.
fn called(line: &Line, scope: &Scope, problems: &mut Problems) -> Option<Called> {
    let Some(tool) = line.value.clone() else {
        problems.add(line.number, format!("`{}` needs a value", line.key));
        return None;
    };
    // (With something inside, it is the tool of that name: `kind`, `name`.)
    if tool == REMOVE && line.inside.is_empty() {
        return removal(line, scope, problems);
    }
    Some(Called { tool, with: given(&line.inside, scope, problems), number: line.number })
}

/// `- call: remove`: the record the component shows is taken away.
fn removal(line: &Line, scope: &Scope, problems: &mut Problems) -> Option<Called> {
    let object = match scope.given {
        Record::None => {
            problems.add(line.number, "`call: remove` removes the record a component shows, so it goes in a component");
            return None;
        }
        Record::Any => return None,
        Record::Of(object) => object,
    };
    if object.live {
        problems.add(line.number, format!("the app fills `{}`, so nothing there can be removed", object.name));
    }
    let with = vec![("place".to_string(), Given::Words(object.name.clone())), ("id".to_string(), Given::Field("id".to_string()))];
    Some(Called { tool: "save-data".to_string(), with, number: line.number })
}

/// What a name in braces sends, or why it cannot be sent.
fn sent(words: &str, scope: &Scope) -> Result<Given, String> {
    let name = value_in(words).unwrap_or_default();
    let known = match scope.given {
        Record::None => false,
        Record::Any => is_name(name),
        Record::Of(object) => name == "id" || object.value(name).is_some(),
    };
    if scope.reply {
        return Err(format!("{words}: a call sends words as they are; only `{SAY}` takes what the person set"));
    }
    match known {
        true => Ok(Given::Field(name.to_string())),
        false => Err(format!("{words}: only a component sends a record's words: one of its values, or `{{id}}`")),
    }
}

/// What each of `lines` gives, by name.
fn given(lines: &[Line], scope: &Scope, problems: &mut Problems) -> Vec<(String, Given)> {
    let mut with: Vec<(String, Given)> = Vec::new();
    for line in lines {
        if with.iter().any(|(name, _)| *name == line.key) {
            problems.add(line.number, format!("`{}` is given twice", line.key));
        }
        let given = match (&line.value, line.inside.as_slice()) {
            (None, []) => {
                problems.add(line.number, format!("`{}` needs a value", line.key));
                continue;
            }
            (None, inside) => Given::Lines(given(inside, scope, problems)),
            (Some(_), [deeper, ..]) => {
                problems.add(deeper.number, format!("nothing sits inside `{}`", line.key));
                continue;
            }
            (Some(words), []) if words.starts_with('{') => match sent(words, scope) {
                Ok(given) => given,
                Err(problem) => {
                    problems.add(line.number, problem);
                    continue;
                }
            },
            (Some(words), []) => Given::Words(words.clone()),
        };
        with.push((line.key.clone(), given));
    }
    with
}

/// The lists the frame shows on every page (`- shows: running` in
/// `ui/layout.md`), each drawn from Markdown: its name there, the component
/// that lays out one line, and the object whose records it draws one for.
/// The frame itself is drawn by the app, not written as a page, so this is
/// where it says which component and which object it puts together. The
/// command palette is the frame's too: its list is over the page while it
/// is open, a line each from its own component.
pub const FRAME_LISTS: [(&str, &str, &str); 2] = [("running", "running-line", "running"), ("palette", "palette-line", "palette")];

/// Where the ids of the frame's own elements start. No page's do: a page's
/// start with its name and a region, and `running` is no region.
const FRAME: &str = "frame";

/// The frame's list `shows`, read as a page reads `- running-line: running`:
/// the component, once for each record of the object. Refused, saying why,
/// when there is no such list, component or object, or the component names
/// a value the object does not have.
pub fn frame_list(shows: &str, ui: &Ui) -> Result<Vec<Placed>, Vec<String>> {
    let Some((_, component, object)) = FRAME_LISTS.iter().find(|(name, _, _)| *name == shows) else {
        return Err(vec![format!("`{shows}`: not a list the frame draws from a component")]);
    };
    let needs = |folder: &str, name: &str| format!("ui/{folder}/{name}.md: missing; the frame shows `{shows}` with it");
    let mut missing = Vec::new();
    if !ui.components.iter().any(|known| known.name == *component) {
        missing.push(needs("components", component));
    }
    if !ui.objects.iter().any(|known| known.name == *object) {
        missing.push(needs("objects", object));
    }
    if !missing.is_empty() {
        return Err(missing);
    }
    let line = Line { key: component.to_string(), value: Some(object.to_string()), word: None, number: 0, inside: Vec::new() };
    let mut problems = Problems { file: "the frame", found: Vec::new() };
    let scope = Scope { contracts: &ui.contracts, every: &ui.contracts, components: &ui.components, objects: &ui.objects, given: Record::None, reply: false };
    let placed = elements(&[line], &format!("{FRAME}/{shows}"), "left", &scope, &mut problems);
    if problems.found.is_empty() { Ok(placed) } else { Err(problems.found) }
}

/// The lists the workspace's panes draw from a component, each with the
/// object whose records it shows there: a pane's tabs, the marks that
/// switch panes in a narrow window, what an empty pane says and offers,
/// and what a tab shows of an instance or an artifact. The workspace is
/// drawn by the app (its split tree is no page), so it asks for these as
/// the frame asks for its own (`FRAME_LISTS`), and the build checks that
/// each component fits its object.
pub const PANE_LISTS: [(&str, &str); 9] = [
    ("pane-tab", "pane-tabs"),
    ("pane-mark", "panes"),
    ("pane-empty", "pane-empty"),
    ("session-kind", "session-kinds"),
    ("turn-line", "turns"),
    ("question-card", "question"),
    ("instance-panel", "instance"),
    ("artifact-card", "artifacts"),
    ("newest-picture-card", "newest-picture"),
];

/// The component `component` once for each record of `object`, read as a
/// page reads `- component: object`, for something the app draws itself
/// and that is no page: its ids start with `under`. Refused, saying why,
/// when the component or the object is missing, or the component names a
/// value the object does not have.
pub fn listed(under: &str, component: &str, object: &str, ui: &Ui) -> Result<Vec<Placed>, Vec<String>> {
    let needs = |folder: &str, name: &str| format!("ui/{folder}/{name}.md: missing; a pane of the workspace shows `{object}` with `{component}`");
    let mut missing = Vec::new();
    if !ui.components.iter().any(|known| known.name == component) {
        missing.push(needs("components", component));
    }
    if !ui.objects.iter().any(|known| known.name == object) {
        missing.push(needs("objects", object));
    }
    if !missing.is_empty() {
        return Err(missing);
    }
    let line = Line { key: component.to_string(), value: Some(object.to_string()), word: None, number: 0, inside: Vec::new() };
    let mut problems = Problems { file: "the workspace", found: Vec::new() };
    let scope = Scope { contracts: &ui.contracts, every: &ui.contracts, components: &ui.components, objects: &ui.objects, given: Record::None, reply: false };
    let placed = elements(&[line], under, "content", &scope, &mut problems);
    if problems.found.is_empty() { Ok(placed) } else { Err(problems.found) }
}

/// The elements on `lines`, a chat's reply: read as a page's are, but only
/// those named `may` may be there, and of the components and objects those of
/// `own`: what the person keeps. Their ids start with `{at}`: where the reply is
/// shown, only the app knows. (The build compiles this file too and reads no
/// reply, hence `allow`.)
#[allow(dead_code)]
pub fn reply(lines: &[Line], may: &[&str], ui: &Ui, own: &Own) -> Result<Vec<Placed>, Vec<String>> {
    let form = (!own.objects.is_empty()).then_some(FORM);
    let named = |name: &str| ui.contracts.iter().find(|contract| contract.name == name);
    let contracts: Vec<Contract> = may.iter().copied().chain(form).filter_map(named).cloned().collect();
    let scope = Scope { contracts: &contracts, every: &ui.contracts, components: &own.components, objects: &own.objects, given: Record::None, reply: true };
    let mut problems = Problems { file: "the reply", found: Vec::new() };
    let placed = elements(lines, "{at}", "content", &scope, &mut problems);
    for one in everything(&placed).into_iter().filter(|one| one.element == FORM && one.fills.is_none()) {
        problems.add(one.number, format!("a form adds to what the person keeps: `- {FORM}: {}`; to ask for anything else, write an input", own.objects[0].name));
    }
    if problems.found.is_empty() { Ok(placed) } else { Err(problems.found) }
}

/// The element that keeps what is typed in it.
#[allow(dead_code)]
pub const FORM: &str = "form";

/// What the person keeps, as a reply may show it: their own objects, and their
/// own components that show at least one of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub components: Vec<Component>,
    pub objects: Vec<Object>,
}

#[allow(dead_code)]
impl Own {
    /// Those of `ui` that do not ship. One the app fills while it runs is not kept by anybody.
    pub fn of(ui: &Ui, shipped: &Ui) -> Own {
        let objects: Vec<Object> = ui.objects.iter().filter(|object| !object.live && !shipped.objects.iter().any(|known| known.name == object.name)).cloned().collect();
        let theirs = ui.components.iter().filter(|component| !shipped.components.iter().any(|known| known.name == component.name));
        let mut own = Own { components: Vec::new(), objects };
        own.components = theirs.filter(|component| own.objects.iter().any(|object| component.shows(object, ui, &own.objects))).cloned().collect();
        own
    }

    /// The components that show the object of this name.
    pub fn that_show(&self, object: &str, ui: &Ui) -> Vec<&str> {
        let Some(object) = self.objects.iter().find(|known| known.name == object) else { return Vec::new() };
        self.components.iter().filter(|component| component.shows(object, ui, &self.objects)).map(|component| component.name.as_str()).collect()
    }
}

#[allow(dead_code)]
impl Component {
    fn shows(&self, object: &Object, ui: &Ui, objects: &[Object]) -> bool {
        let mut its = Problems { file: &self.file, found: Vec::new() };
        let scope = Scope { contracts: &ui.contracts, every: &ui.contracts, components: &[], objects, given: Record::Of(object), reply: false };
        elements(&self.lines, "{at}", "", &scope, &mut its);
        its.found.is_empty()
    }
}

/// What the gallery, `page`, does not show yet: every look and every size
/// of every element, by its path. One line each.
pub fn not_shown(file: &str, page: &[Placed], contracts: &[Contract]) -> Vec<String> {
    let mut missing = Vec::new();
    let page = everything(page);
    for contract in contracts {
        let shown: Vec<&Placed> = page.iter().copied().filter(|placed| placed.element == contract.name).collect();
        if shown.is_empty() {
            missing.push(format!("{file}: does not show {}", contract.name));
            continue;
        }
        for look in contract.looks.iter().filter(|look| !shown.iter().any(|placed| placed.look.as_ref() == Some(look))) {
            missing.push(format!("{file}: does not show {}.{look}", contract.name));
        }
        for size in contract.sizes.iter().filter(|size| !shown.iter().any(|placed| placed.size.as_ref() == Some(size))) {
            missing.push(format!("{file}: does not show {}.{size}", contract.name));
        }
    }
    missing
}

/// Every element in `placed`, however deep.
pub fn everything(placed: &[Placed]) -> Vec<&Placed> {
    let mut all = Vec::new();
    for one in placed {
        all.push(one);
        all.extend(everything(&one.elements));
        for part in &one.parts {
            all.extend(everything(&part.elements));
        }
    }
    all
}

/// The Rust for the elements, their looks and `element`, all checked. One
/// variant per element, and one name per look, so the app's drawing code
/// must cover each or it does not compile. `{:?}` writes words as a Rust
/// literal.
pub fn code(contracts: &[Contract]) -> String {
    let mut out = String::from("// Written by crates/core/build.rs from the files in ui/.\n// Edit those files, not this one.\n\n");
    let derive = "#[derive(Clone, Copy, Debug, PartialEq)]\n";
    let element = "#[derive(Clone, Debug, PartialEq)]\n";

    write!(out, "/// An element, with what it was given.\n{element}pub enum Element {{\n").unwrap();
    for contract in contracts {
        write!(out, "    /// {}\n    {}", contract.about, type_name(&contract.name)).unwrap();
        let mut fields: Vec<String> = contract.data.iter().map(|datum| format!("{}: {}", field_name(&datum.name), datum.kind.rust())).collect();
        if !contract.looks.is_empty() {
            fields.push(format!("look: {}Look", type_name(&contract.name)));
        }
        if !contract.sizes.is_empty() {
            fields.push("size: Size".to_string());
        }
        match contract.holds {
            Holds::Nothing => {}
            Holds::Elements => fields.push("holds: Arc<[Node]>".to_string()),
            Holds::Parts { .. } => fields.push("holds: Arc<[Part]>".to_string()),
        }
        if !fields.is_empty() {
            write!(out, " {{ {} }}", fields.join(", ")).unwrap();
        }
        out.push_str(",\n");
    }
    out.push_str("}\n\n");

    for contract in contracts.iter().filter(|contract| !contract.looks.is_empty()) {
        write!(out, "/// Every look `{}` has.\n{derive}pub enum {}Look {{\n", contract.name, type_name(&contract.name)).unwrap();
        for look in &contract.looks {
            writeln!(out, "    {},", type_name(look)).unwrap();
        }
        out.push_str("}\n\n");
        // The first look stands for the theme's (a theme's `components.md`).
        let named: Vec<String> = contract.looks.iter().map(|look| format!("{look:?} => Some(Self::{}),", type_name(look))).collect();
        write!(
            out,
            "impl {0}Look {{\n    /// The look a page gets when it names none: whichever the shown theme picks.\n    pub const THEMES: Self = Self::{1};\n\n    /// The look by its name in the element's file.\n    pub fn named(name: &str) -> Option<Self> {{\n        match name {{ {2} _ => None }}\n    }}\n}}\n\n",
            type_name(&contract.name),
            type_name(&contract.looks[0]),
            named.join(" ")
        )
        .unwrap();
    }

    // One arm per element: what makes it from what a page gave it. Pages
    // and components are not written as Rust: the app reads them (fill.rs),
    // the shipped ones and those saved while it runs alike.
    out.push_str("/// The element `made` is, from what its page gave it.\npub(crate) fn element(made: &Made) -> Element {\n    match made.name() {\n");
    for contract in contracts {
        let element = type_name(&contract.name);
        let mut fields: Vec<String> = Vec::new();
        for (index, datum) in contract.data.iter().enumerate() {
            let first = index == 0;
            let value = match datum.kind {
                Kind::Text => format!("made.text({:?}, {first})", datum.name),
                Kind::OptionalText => format!("made.some({:?}, {first})", datum.name),
                Kind::Number => format!("made.number({:?})", datum.name),
                Kind::OptionalNumber => format!("made.some_number({:?})", datum.name),
                Kind::YesNo => format!("made.yes({:?})", datum.name),
                Kind::Tool => format!("made.call({:?})", datum.name),
                Kind::Object => "made.keeps()".to_string(),
                Kind::Value => "made.change()".to_string(),
            };
            fields.push(format!("{}: {value}", field_name(&datum.name)));
        }
        if !contract.looks.is_empty() {
            fields.push(format!("look: {element}Look::named(made.look()).expect(\"a page is checked before it is drawn\")"));
        }
        if !contract.sizes.is_empty() {
            fields.push("size: made.size()".to_string());
        }
        match contract.holds {
            Holds::Nothing => {}
            Holds::Elements => fields.push("holds: made.holds()".to_string()),
            Holds::Parts { .. } => fields.push("holds: made.parts()".to_string()),
        }
        let fields = if fields.is_empty() { String::new() } else { format!(" {{ {} }}", fields.join(", ")) };
        writeln!(out, "        {:?} => Element::{element}{fields},", contract.name).unwrap();
    }
    out.push_str("        name => unreachable!(\"{name}: a page is checked before it is drawn\"),\n    }\n}\n\n");

    out.push_str("/// Every measure an element has, as its file in `ui/elements/` names it.\npub mod measure {\n");
    for contract in contracts {
        for (name, px) in &contract.measures {
            writeln!(out, "    pub const {}: super::Measure = super::Measure {{ element: {:?}, name: {name:?}, px: {px:?} }};", constant(&format!("{}.{name}", contract.name)), contract.name).unwrap();
        }
    }
    out.push_str("}\n\n");
    out
}

/// A name as a Rust type: `project-card` gives `ProjectCard`.
fn type_name(name: &str) -> String {
    name.split('-').map(|word| word[..1].to_uppercase() + &word[1..]).collect()
}

/// A name as a Rust field: `project-card` gives `project_card`.
fn field_name(name: &str) -> String {
    name.replace('-', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with no components.
    fn page(file: &str, name: &str, text: &str, contracts: &[Contract]) -> Result<Vec<Placed>, Vec<String>> {
        super::page(file, name, text, &Ui { contracts: contracts.to_vec(), ..Ui::default() })
    }

    const BUTTON: &str = "Does one thing.\n\n## data\n- label: text\n- hint: text, optional\n\n## looks\n- primary\n- quiet\n\n## sizes\n- medium\n- small\n";

    fn button() -> Contract {
        contract("button.md", "button", BUTTON).unwrap()
    }

    fn home(lines: &str) -> Result<Vec<Placed>, Vec<String>> {
        page("home.md", "home", &format!("## content\n{lines}\n"), &[button()])
    }

    /// What is wrong with a page whose content is `lines` (which start on line 2).
    fn wrong(lines: &str) -> Vec<String> {
        home(lines).unwrap_err()
    }

    #[test]
    fn the_regions_are_the_pages_own() {
        assert_eq!(REGIONS, crate::Region::ALL.map(crate::Region::name));
    }

    #[test]
    fn a_path_names_an_element_its_look_and_its_size() {
        let asked = |path: &str| {
            let placed = home(&format!("- {path}: Open")).unwrap().remove(0);
            (placed.look.unwrap(), placed.size.unwrap())
        };
        let pair = |look: &str, size: &str| (look.to_string(), size.to_string());
        // None asked for: the first of each.
        assert_eq!(asked("button"), pair("primary", "medium"));
        assert_eq!(asked("button.quiet"), pair("quiet", "medium"));
        assert_eq!(asked("button.small"), pair("primary", "small"));
        assert_eq!(asked("button.quiet.small"), pair("quiet", "small"));
        // One order, so one way to write it.
        for path in ["button.small.quiet", "button.loud", "button.quiet.quiet"] {
            assert!(wrong(&format!("- {path}: Open"))[0].contains("(a look, then a size: primary, quiet, medium, small)"), "{path}");
        }
        assert_eq!(home("- button: Open").unwrap()[0].id, "home/content/1");
    }

    /// The rule the design rests on: a page cannot style one place.
    #[test]
    fn a_page_cannot_write_a_colour_or_a_measure() {
        for line in ["color: #FF0000", "background: color-accent", "padding: 12", "look: quiet"] {
            let problems = wrong(&format!("- button: Open\n  - {line}"));
            assert_eq!(problems.len(), 1, "{line}");
            assert!(problems[0].starts_with("home.md, line 3: button takes no `"), "{}", problems[0]);
            assert!(problems[0].contains("inside it (hint)"), "{}", problems[0]);
        }
        let styled = page("home.md", "home", "## style\n- color: red\n", &[button()]).unwrap_err();
        assert_eq!(styled, ["home.md, line 1: `## style`: not a region (header, left, content, right, footer), or `## api`"]);
        let element = contract("button.md", "button", &format!("{BUTTON}\n## style\n- color: red\n")).unwrap_err();
        assert_eq!(element, ["button.md, line 15: `## style`: an element has data, looks, sizes, measures and what it holds; its colours are the theme's"]);
    }

    /// One thing, one name: a name that would mean two things is refused.
    #[test]
    fn a_name_is_said_once() {
        let twice = contract("a.md", "a", "Words.\n## data\n- small: text\n## sizes\n- small\n").unwrap_err();
        assert_eq!(twice, ["a.md, line 5: `small`: one name, with no dot, used once in the file"]);
        let heading = contract("a.md", "a", "# a\nWords.\n").unwrap_err();
        assert_eq!(heading, ["a.md, line 1: `# a`: the file's name is its name already"]);
        assert_eq!(wrong("- button: Open\n  - hint: a\n  - hint: b"), ["home.md, line 4: `hint` is given twice"]);
    }

    #[test]
    fn a_page_gives_an_element_what_it_takes() {
        assert_eq!(wrong("- slider: 3"), ["home.md, line 2: `slider`: not an element (button)"]);
        assert_eq!(wrong("- button"), ["home.md, line 2: button needs its label: `- button: ...`"]);
        assert_eq!(wrong("- button: {title}"), ["home.md, line 2: {title}: a page's words are written here; a component shows a record's, `- some-card: some-object`, and a page counts them, `{count some-object}`"]);
        let progress = contract("progress.md", "progress", "How far.\n## data\n- percent: number\n").unwrap();
        let far = |value: &str| page("home.md", "home", &format!("## content\n- progress: {value}\n"), std::slice::from_ref(&progress));
        assert_eq!(far("most").unwrap_err(), ["home.md, line 2: `most`: percent is a number"]);
        assert!(far("NaN").is_err());
        assert_eq!(far("60").unwrap()[0].data, [("percent".to_string(), "60".to_string())]);
        assert!(code(std::slice::from_ref(&progress)).contains("\"progress\" => Element::Progress { percent: made.number(\"percent\") },"));
    }

    #[test]
    fn a_line_inside_a_tool_is_what_it_is_called_with() {
        let press = contract("press.md", "press", "Does it.\n## data\n- label: text\n- call: tool\n").unwrap();
        let read = |lines: &str| page("home.md", "home", &format!("## content\n{lines}\n"), std::slice::from_ref(&press));
        let home = read("- press: Dark\n  - call: set-look\n    - variation: dark\n- press: Still").unwrap();
        let code = code(std::slice::from_ref(&press));
        assert!(code.contains("Press { label: Words, call: Option<Call> }"), "{code}");
        assert!(code.contains("\"press\" => Element::Press { label: made.text(\"label\", true), call: made.call(\"call\") },"), "{code}");
        let call = Called { tool: "set-look".to_string(), with: vec![("variation".to_string(), Given::Words("dark".to_string()))], number: 3 };
        assert_eq!(home[0].calls, [("call".to_string(), call)]);
        assert!(home[1].calls.is_empty());

        let wrong = |lines: &str| read(&format!("- press: A\n  - call: set-look\n{lines}")).unwrap_err();
        assert_eq!(wrong("    - variation"), ["home.md, line 4: `variation` needs a value"]);
        assert_eq!(wrong("    - a: b\n    - a: c"), ["home.md, line 5: `a` is given twice"]);
        assert_eq!(wrong("    - a: b\n      - c: d"), ["home.md, line 5: nothing sits inside `a`"]);
        assert_eq!(wrong("  - call: again"), ["home.md, line 4: `call` is given twice"]);
        assert_eq!(read("- press: A\n  - call").unwrap_err(), ["home.md, line 3: `call` needs a value"]);
    }

    #[test]
    fn a_part_may_say_what_picking_it_does() {
        let menu = contract("menu.md", "menu", "Choices.\n## data\n- label: text\n## holds\n- item: text, tool\n").unwrap();
        let read = |lines: &str| page("home.md", "home", &format!("## content\n- menu: A\n{lines}\n"), std::slice::from_ref(&menu));
        let home = read("  - item: Dark\n    - call: set-look\n      - variation: dark\n  - item: Still").unwrap();
        assert!(code(std::slice::from_ref(&menu)).contains("\"menu\" => Element::Menu { label: made.text(\"label\", true), holds: made.parts() },"));
        let call = Called { tool: "set-look".to_string(), with: vec![("variation".to_string(), Given::Words("dark".to_string()))], number: 4 };
        assert_eq!(home[0].parts, [PlacedPart { words: "Dark".to_string(), call: Some(call), elements: Vec::new() }, PlacedPart { words: "Still".to_string(), call: None, elements: Vec::new() }]);
        assert_eq!(read("  - item: A\n    - menu: B").unwrap_err(), ["home.md, line 4: inside `item` goes one line, `- call: ...`"]);
    }

    #[test]
    fn a_page_names_its_routes() {
        let read = |lines: &str| api("notes.md", "notes", &format!("## api\n{lines}\n## content\n- label: A\n"));
        let routes = read("- add-note: save-data\n  - place: projects\n- dark: set-preferences\n  - variation: dark").unwrap();
        assert_eq!(routes.iter().map(|route| (route.name.as_str(), route.call.tool.as_str())).collect::<Vec<_>>(), [("add-note", "save-data"), ("dark", "set-preferences")]);
        assert_eq!(routes[0].call.with, [("place".to_string(), Given::Words("projects".to_string()))]);
        assert_eq!(read("- a: b\n- a: c").unwrap_err(), ["notes.md, line 3: `a` is named twice"]);
        assert_eq!(read("- a: other/route").unwrap_err(), ["notes.md, line 2: `other/route`: a route names one of the app's tools, not another route"]);
        assert_eq!(read("- a: save-data\n  - title: {title}").unwrap_err(), ["notes.md, line 3: {title}: only a component sends a record's words: one of its values, or `{id}`"]);
        assert_eq!(read("- a").unwrap_err(), ["notes.md, line 2: `a` needs a value"]);
        // The page reads past it.
        assert!(page("notes.md", "notes", "## api\n- a: b\n## content\n- button: A\n", &[button()]).is_ok());
    }

    const CARD: &str = "A box.\n## data\n- title: text\n- shut: yes or no\n## holds\n- elements\n";
    const TAB: &str = "Tabs.\n## holds\n- tab: text, elements\n";

    fn holders() -> Vec<Contract> {
        vec![button(), contract("card.md", "card", CARD).unwrap(), contract("tab.md", "tab", TAB).unwrap()]
    }

    #[test]
    fn an_element_holds_what_is_inside_its_line() {
        let held = |lines: &str| page("home.md", "home", &format!("## content\n{lines}\n"), &holders());
        let page = held("- card: Look\n  - shut: yes\n  - button.quiet: A\n  - card: In\n    - button.small: B\n- tab\n  - tab: One\n    - button: C\n  - tab: Two").unwrap();
        assert_eq!(page[0].elements.iter().map(|placed| placed.element.as_str()).collect::<Vec<_>>(), ["button", "card"]);
        assert_eq!(page[1].parts.iter().map(|part| (part.words.as_str(), part.elements.len())).collect::<Vec<_>>(), [("One", 1), ("Two", 0)]);
        // Every id its own: what an element remembers is kept by it.
        let ids: std::collections::HashSet<&str> = everything(&page).iter().map(|placed| placed.id.as_str()).collect();
        assert_eq!(ids.len(), 6, "{ids:?}");
        // The gallery counts what is inside too.
        assert!(not_shown("g.md", &page, &holders()).is_empty());
        assert_eq!(page[0].data, [("title".to_string(), "Look".to_string()), ("shut".to_string(), "yes".to_string())]);
        assert_eq!(page[0].elements[1].elements[0].size.as_deref(), Some("small"));
        let code = code(&holders());
        assert!(code.contains("Card { title: Words, shut: bool, holds: Arc<[Node]> }"), "{code}");
        assert!(code.contains("\"card\" => Element::Card { title: made.text(\"title\", true), shut: made.yes(\"shut\"), holds: made.holds() },"), "{code}");
        assert!(code.contains("\"tab\" => Element::Tab { holds: made.parts() },"), "{code}");

        assert_eq!(held("- tab").unwrap_err(), ["home.md, line 2: tab needs a `tab` inside it"]);
        assert_eq!(held("- card: A\n  - shut: maybe").unwrap_err(), ["home.md, line 3: `maybe`: shut is yes or no"]);
        assert_eq!(held("- card: A\n  - title: B").unwrap_err(), ["home.md, line 3: the words on card's own line are its title"]);
        let coloured = held("- card: A\n  - button: B\n    - color: red\n  - color: red").unwrap_err();
        assert!(coloured[0].starts_with("home.md, line 4: button takes no `color`"), "{coloured:?}");
        assert!(coloured[1].starts_with("home.md, line 5: card takes no `color` inside it (shut, any element)"), "{coloured:?}");
    }

    #[test]
    fn data_inside_a_holder_is_not_named_as_an_element_is() {
        let form = contract("form.md", "form", "A form.\n## data\n- title: text\n- button: text\n## holds\n- elements\n").unwrap();
        assert_eq!(clashes(&[form, button()]), ["ui/elements/form.md: `button` is an element, and form holds elements: another name"]);
        assert!(clashes(&holders()).is_empty());
    }

    #[test]
    fn the_gallery_shows_every_look_and_every_size() {
        let shown = home("- button: A\n- button.small: B").unwrap();
        assert_eq!(not_shown("gallery.md", &shown, &[button()]), ["gallery.md: does not show button.quiet"]);
        assert_eq!(not_shown("gallery.md", &[], &[button()]), ["gallery.md: does not show button"]);
        assert!(not_shown("gallery.md", &home("- button: A\n- button.quiet.small: B").unwrap(), &[button()]).is_empty());
    }

    #[test]
    fn the_rust_has_one_variant_per_element_and_one_name_per_look() {
        let page = home("- button: Say \"hi\"\n- button.quiet: B\n  - hint: C").unwrap();
        assert_eq!((page[0].look.as_deref(), page[1].look.as_deref()), (Some("primary"), Some("quiet")));
        let code = code(&[button()]);
        for expected in [
            "    /// Does one thing.\n    Button { label: Words, hint: Option<Words>, look: ButtonLook, size: Size },",
            "pub enum ButtonLook {\n    Primary,\n    Quiet,\n}",
            "\"button\" => Element::Button { label: made.text(\"label\", true), hint: made.some(\"hint\", false), look: ButtonLook::named(made.look()).expect(\"a page is checked before it is drawn\"), size: made.size() },",
        ] {
            assert!(code.contains(expected), "{expected}\nnot in\n{code}");
        }
    }

    const FORM: &str = "Fields.\n## data\n- object: object\n- button: text, optional\n## holds\n- field: text, elements\n";
    const PRESS: &str = "Does it.\n## data\n- label: text\n- call: tool\n";
    const THINGS: &str = "Things.\n## data\n- title: text\n  - hint: What it is called\n- about: text, optional\n- tags: list\n- shelf: one of shelves\n";
    const SHELVES: &str = "Shelves.\n## data\n- name: text\n## source\n- app\n";
    const TAGGED: &str = "One thing.\n## layout\n- card: {title}\n  - button: {about}\n  - button.quiet: {tags}\n";

    fn file(folder: &str, name: &str, text: &str) -> File {
        File { folder: folder.to_string(), name: name.to_string(), text: text.to_string() }
    }

    /// Things on shelves, and a component that shows a thing.
    fn ui() -> Ui {
        let mut ui = Ui { contracts: holders(), ..Ui::default() };
        let files = [
            file("elements", "form", FORM),
            file("elements", "press", PRESS),
            file("objects", "things", THINGS),
            file("objects", "shelves", SHELVES),
            file("components", "tagged", TAGGED),
        ];
        assert_eq!(ui.add("", &files), Vec::<String>::new());
        ui
    }

    /// What is wrong when `files` are added to it.
    fn adding(files: &[File]) -> Vec<String> {
        ui().add("", files)
    }

    /// The page `lines` make, and what is wrong with one.
    fn shown(lines: &str) -> Vec<Placed> {
        super::page("home.md", "home", &format!("## content\n{lines}\n"), &ui()).unwrap()
    }

    fn refused(lines: &str) -> Vec<String> {
        super::page("home.md", "home", &format!("## content\n{lines}\n"), &ui()).unwrap_err()
    }

    #[test]
    fn an_object_says_what_it_holds() {
        let ui = ui();
        let things = &ui.objects[0];
        assert_eq!((things.name.as_str(), things.live), ("things", false));
        assert_eq!(things.values[0], Value { name: "title".to_string(), kind: ValueKind::Text, hint: Some("What it is called".to_string()) });
        assert_eq!(things.values[3].kind, ValueKind::OneOf("shelves".to_string()));
        assert!(ui.objects[1].live);

        let wrong = |text: &str| object("o.md", "o", text, &Words::default()).unwrap_err();
        assert_eq!(wrong("O.\n## data\n- title: words\n"), [format!("o.md, line 3: `title`: write `- title: ` and one of {VALUE_KINDS}")]);
        // Each kind it names there is one, read back as it is written.
        for kind in VALUE_KINDS.split('`').filter(|part| part.chars().any(|letter| letter.is_alphabetic()) && ![" or ", " and "].contains(part)) {
            assert_eq!(ValueKind::read(kind).map(|read| read.written()).as_deref(), Some(kind));
        }
        assert_eq!(wrong("O.\n"), ["o.md, line 1: it holds nothing: add `## data`"]);
        assert_eq!(wrong("O.\n## data\n- a: text\n  - size: 3\n"), ["o.md, line 4: inside `a` goes only `- hint: ...`, once"]);
        assert_eq!(wrong("O.\n## data\n- a: text\n## source\n- the-web\n"), ["o.md, line 4: `## source` says only `- app`, or `- app: one` when it has one record: the app fills it. Left out, it is what is saved"]);
        assert_eq!(wrong("O.\n## looks\n- big\n")[0], "o.md, line 2: `## looks`: an object has data, and maybe a source");
        // What is picked is another object's.
        assert_eq!(adding(&[file("objects", "o", "O.\n## data\n- a: one of boxes\n")]), ["objects/o.md: `a`: `boxes` is not an object (things, shelves, o)"]);
    }

    #[test]
    fn a_page_says_which_records_a_component_shows() {
        let page = shown("- tagged: things");
        let shows = page[0].shows.as_ref().unwrap();
        assert_eq!((shows.object.as_str(), page[0].id.as_str(), shows.values.len()), ("things", "home/content/1", 4));
        // Its ids start where the page and the record put it.
        assert_eq!(shows.layout[0].elements.iter().map(|placed| placed.id.as_str()).collect::<Vec<_>>(), ["{at}/1/1/1", "{at}/1/2/1"]);

        assert_eq!(refused("- tagged"), ["home.md, line 2: say what it shows, `- tagged: ...` (things, shelves)"]);
        assert_eq!(refused("- tagged: boxes"), ["home.md, line 2: `boxes` is not an object: say what it shows, `- tagged: ...` (things, shelves)"]);
        let [nothing_else] = &refused("- tagged: things\n  - button: None")[..] else { panic!() };
        assert!(["home.md, line 3: `button`", "`- empty: ...`", "`- order: ...`", "`- only: some-value = words`", "not possible"].iter().all(|part| nothing_else.contains(part)), "{nothing_else}");
        // As they were added, turned round, or by a value; the order is no element.
        assert_eq!((&shows.order, &shows.only), (&Order::default(), &Vec::new()));
        let asked = |inside: &str| shown(&format!("- tagged: things\n  - {inside}")).remove(0);
        let order = |written: &str| asked(&format!("order: {written}")).shows.unwrap().order.written();
        assert_eq!(asked("order: newest first").elements, []);
        assert_eq!(["newest first", "Oldest first", "title", "Title, Highest first", "title, oldest first"].map(order), [Some("newest first"), None, Some("title"), Some("title, highest first"), Some("title")].map(|order| order.map(str::to_string)));
        assert_eq!(refused("- tagged: things\n  - order: by title"), ["home.md, line 3: `- order: by title`: write `newest first`, `oldest first`, or one of things's values, `title` or `title, highest first` (title, about, tags, shelf); left out, they stand as they were added"]);
        assert_eq!(refused("- tagged: things\n  - order: title, sideways").len(), 1);
        assert_eq!(refused("- tagged: things\n  - order: title\n  - order: about"), ["home.md, line 4: `order` is given twice"]);
        // Which of them: each thing that must be so.
        let only = asked("only: Title = The red one\n  - only: tags: home").shows.unwrap().only;
        assert_eq!(only.iter().map(Only::written).collect::<Vec<_>>(), ["title = The red one", "tags = home"]);
        assert!(refused("- tagged: things\n  - only: colour = red")[0].contains("write one of things's values and what it is, `title = some words` (title, about, tags, shelf)"));
        assert_eq!(refused("- tagged: things\n  - only: title"), ["home.md, line 3: `- only`: `title`: say what it is, `title = some words`"]);
        // The same layout, for an object without the values it names.
        assert_eq!(
            refused("- tagged: shelves"),
            [
                "home.md, line 2: tagged cannot show shelves: components/tagged.md, line 3: {title}: shelves has only name",
                "home.md, line 2: tagged cannot show shelves: components/tagged.md, line 4: {about}: shelves has only name",
                "home.md, line 2: tagged cannot show shelves: components/tagged.md, line 5: {tags}: shelves has only name",
            ]
        );
    }

    #[test]
    fn a_component_is_only_a_layout() {
        let wrong = |text: &str| component("c.md", "c", text, &ui().contracts, &Words::default()).unwrap_err();
        assert_eq!(wrong("A.\n## object\n- things\n## layout\n- button: B\n"), ["c.md, line 2: `## object`: a component has only `## layout`; the page says what it shows"]);
        assert_eq!(wrong("A.\n"), ["c.md, line 1: it shows nothing: add `## layout`"]);
        assert_eq!(wrong("## layout\n- button: B\n"), ["c.md, line 1: say what it is, in words, first"]);
        assert!(wrong("A.\n## layout\n- button: {title}\n  - color: red\n")[0].starts_with("c.md, line 4: button takes no `color`"));
        assert_eq!(wrong("A.\n## layout\n- card: A\n  - shut: {title}\n"), ["c.md, line 4: {title}: shut is not words, so no value goes there; to show it and change it write `- change: some-object.title`, and its kind makes the control"]);
        assert_eq!(adding(&[file("components", "button", "A.\n## layout\n- button: B\n")]), ["components/button.md, line 1: `button` is an element already: another name"]);
        // A list comes once for each: that is known when a page shows it.
        let mut ui = ui();
        assert!(ui.add("", &[file("components", "each", "A.\n## layout\n- card: {tags}\n  - button: A\n")]).is_empty());
        let each = super::page("home.md", "home", "## content\n- each: things\n", &ui).unwrap_err();
        assert_eq!(each, ["home.md, line 2: each cannot show things: components/each.md, line 3: `card` comes once for each, so it holds nothing"]);
    }

    /// A record's id is words like its values: an element that shows a
    /// terminal, say, is given the id its record has.
    #[test]
    fn a_component_gives_an_element_its_records_id() {
        let mut ui = ui();
        assert!(ui.add("", &[file("components", "named", "A.\n## layout\n- button: {id}\n")]).is_empty());
        assert!(super::page("home.md", "home", "## content\n- named: things\n", &ui).is_ok());
        // Still only what a record has.
        assert!(ui.add("", &[file("components", "wrong", "A.\n## layout\n- button: {nope}\n")]).is_empty());
        let wrong = super::page("home.md", "home", "## content\n- wrong: things\n", &ui).unwrap_err();
        assert!(wrong[0].contains("{nope}: things has only "), "{wrong:?}");
        // And only words: an id is not yes or no.
        let shut = component("c.md", "c", "A.\n## layout\n- card: A\n  - shut: {id}\n", &ui.contracts, &ui.words).unwrap_err();
        assert_eq!(shut, ["c.md, line 4: {id}: shut is not words"]);
    }

    #[test]
    fn a_form_has_a_field_for_each_value_of_its_object() {
        let words = |fills: &Fills| fills.fields.iter().map(|field| field.words.clone()).collect::<Vec<_>>();
        let page = shown("- form: things\n- form: things\n  - field: Shelf\n  - field: Title\n  - button: Add");
        let (all, some) = (page[0].fills.as_ref().unwrap(), page[1].fills.as_ref().unwrap());
        assert_eq!(words(all), ["Title", "About", "Tags", "Shelf"]);
        assert_eq!((words(some), some.rest.clone()), (vec!["Shelf".to_string(), "Title".to_string()], vec!["about".to_string(), "tags".to_string()]));
        // What is picked: each shelf, by its first value.
        assert_eq!(some.fields[0].offers, Some(("shelves".to_string(), "name".to_string())));
        assert_eq!(page[1].data, [("button".to_string(), "Add".to_string())]);
        assert!(!all.changes && !all.live);

        assert_eq!(refused("- form: things\n  - field: Title"), ["home.md, line 2: things needs `shelf`: add `- field: Shelf`"]);
        assert_eq!(refused("- form: things\n  - field: Colour\n  - field: Title\n  - field: Shelf"), ["home.md, line 3: `Colour`: things has no `colour` (title, about, tags, shelf)"]);
        assert_eq!(refused("- form: boxes"), ["home.md, line 2: `boxes` is not an object (things, shelves)"]);
        assert_eq!(refused("- form: things\n  - field: Title\n    - button: A\n  - field: Shelf"), ["home.md, line 4: nothing sits inside: the object says how it is asked for"]);
        // With no object its fields are as written, and it keeps nothing.
        assert_eq!(shown("- form\n  - field: Name\n    - button: A")[0].parts.len(), 1);
        assert_eq!(refused("- form\n  - button: Add\n  - field: Name"), ["home.md, line 2: it keeps nothing, so it has no button: say what it fills in, `- form: some-object`"]);
    }

    /// In a component a form changes the record shown, and a button may
    /// take it away: neither says which record, or where it is kept.
    #[test]
    fn a_component_changes_and_removes_the_record_it_shows() {
        let with = |layout: &str, line: &str| {
            let mut ui = ui();
            let problems = ui.add("", &[file("components", "one", &format!("One.\n## layout\n{layout}\n"))]);
            assert!(problems.is_empty(), "{problems:?}");
            super::page("home.md", "home", &format!("## content\n- one: {line}\n"), &ui)
        };
        let page = with("- form\n  - field: Title\n- press: Remove\n  - call: remove", "things").unwrap();
        let layout = &page[0].shows.as_ref().unwrap().layout;
        let fills = layout[0].fills.as_ref().unwrap();
        assert!(fills.changes);
        assert_eq!(fills.rest, ["about", "tags", "shelf"]);
        let call = &layout[1].calls[0].1;
        assert_eq!(call.tool, "save-data");
        assert_eq!(call.with, [("place".to_string(), Given::Words("things".to_string())), ("id".to_string(), Given::Field("id".to_string()))]);

        assert_eq!(with("- press: Remove\n  - call: remove", "shelves").unwrap_err(), ["home.md, line 2: one cannot show shelves: components/one.md, line 4: the app fills `shelves`, so nothing there can be removed"]);
        assert_eq!(refused("- press: Remove\n  - call: remove"), ["home.md, line 3: `call: remove` removes the record a component shows, so it goes in a component"]);
        assert_eq!(adding(&[file("components", "one", "One.\n## layout\n- form: things\n")]), ["components/one.md, line 3: in a component a form changes the record shown: write only `- form`"]);
        // Any other call sends what the record says, by name.
        let page = with("- press: Go\n  - call: keep\n    - id: {id}\n    - title: {title}", "things").unwrap();
        let sent = &page[0].shows.as_ref().unwrap().layout[0].calls[0].1.with;
        assert_eq!(*sent, [("id".to_string(), Given::Field("id".to_string())), ("title".to_string(), Given::Field("title".to_string()))]);
        assert!(with("- press: Go\n  - call: keep\n    - id: {colour}", "things").unwrap_err()[0].contains("{colour}: only a component sends a record's words"));
    }

    #[test]
    fn a_shipped_record_is_read_from_its_file() {
        let read = |text: &str| record("one.md", "one", text);
        assert_eq!(read("## data\n- title: One: two\n"), Ok(vec![("title".to_string(), "One: two".to_string())]));
        assert_eq!(read("## data\n- title\n"), Err(vec!["one.md, line 2: `title`: write `- title: ...`".to_string()]));
        assert_eq!(read("## looks\n- big\n").unwrap_err()[0], "one.md, line 1: `## looks`: a record has only data");
    }

    /// A record that ships fits its object, and none ships in one the app
    /// fills; a page says what shows while there are none.
    #[test]
    fn an_object_ships_what_fits_it_or_a_page_says_what_shows() {
        let one = file("data/things", "one", "## data\n- title: One\n- shelf: Top\n");
        let mut with = ui();
        assert!(with.add("", &[one, file("pages", "a", "## content\n- tagged: things\n")]).is_empty());
        assert_eq!(with.records[0].1[0].0, "one");
        assert_eq!(adding(&[file("pages", "a", "## content\n- tagged: things\n")]), ["pages/a.md, line 2: nothing ships in `things`, so say what shows then: `- empty: ...` inside"]);
        assert_eq!(
            adding(&[file("data/things", "one", "## data\n- colour: red\n"), file("data/lost", "a", "## data\n- a: b\n"), file("data/shelves", "a", "## data\n- name: b\n")]),
            [
                "data/things/one.md: no `colour` there",
                "data/things/one.md: needs `title`",
                "data/things/one.md: needs `shelf`",
                "data/lost: there is no object `lost`",
                "data/shelves: the app fills `shelves` while it runs, so nothing ships in it",
            ]
        );
    }

    /// What is added beside what ships takes a name of its own, but for a page.
    #[test]
    fn a_name_that_ships_is_taken() {
        let mut ui = ui();
        assert!(ui.add("", &[file("pages", "notes", "## content\n- button: A\n")]).is_empty());
        let again = [file("pages", "notes", "## content\n- button: B\n"), file("objects", "things", THINGS), file("components", "tagged", TAGGED)];
        assert_eq!(
            ui.add("", &again),
            [
                "objects/things.md: `things` is an object the app ships: another name",
                "components/tagged.md: `tagged` is a component the app ships: another name",
            ]
        );
        // A page of the person's stands in the place of the one by its name, and there is one still.
        assert_eq!(ui.pages.iter().filter(|page| &*page.name == "notes").count(), 1);
    }

    /// A theme's `components.md` names elements and looks they have.
    #[test]
    fn an_elements_measures_are_px_and_a_theme_may_change_them() {
        let grid = contract("grid.md", "grid", "Tiles.\n\n## measures\n- tile: 148\n").unwrap();
        assert_eq!(grid.measures, [("tile".to_string(), 148.)]);
        assert_eq!(contract("grid.md", "grid", "Tiles.\n\n## measures\n- tile: wide\n").unwrap_err(), ["grid.md, line 4: `tile`: write its px, `- tile: 320`, at most 4000"]);
        let contracts = [grid];
        let theme = "Wide.\n\n## measures\n- grid.tile: 200\n";
        assert_eq!(measures("c.md", theme, &contracts).unwrap(), [("grid".to_string(), "tile".to_string(), 200.)]);
        assert!(looks("c.md", theme, &contracts).unwrap().is_empty(), "each reads its own section");
        assert_eq!(
            measures("c.md", "Wrong.\n\n## measures\n- grid.gap: 2\n- grid.tile: -1\n", &contracts).unwrap_err(),
            ["c.md, line 4: `grid.gap`: not a measure an element has; write `element.measure`", "c.md, line 5: `grid.tile`: write its px, `- grid.tile: 320`, at most 4000"]
        );
    }

    #[test]
    fn every_language_says_the_same_things_and_fills_in_the_same_places() {
        let read = |code: &str, text: &str| language(&format!("{code}.md"), code, text).0;
        let english = read("en", "English\n\n## chat\n- send: Send\n- reading: Reading {name}\n");
        assert_eq!(english.name, "English");
        assert!(untranslated(&english, &read("es", "Español\n\n## chat\n- reading: Leyendo {name}\n- send: Enviar\n")).is_empty(), "in any order");
        assert_eq!(
            untranslated(&english, &read("es", "Español\n\n## chat\n- reading: Leyendo\n- stop: Parar\n")),
            ["ui/words/es.md, line 4: `chat.reading` fills in nothing; it must fill in {name}", "ui/words/es.md, line 5: `chat.stop`: no word of the app has this key", "ui/words/es.md: no `chat.send`"]
        );
    }

    #[test]
    fn a_file_points_at_a_word_by_its_key_and_a_key_that_is_not_there_is_refused_with_its_line() {
        let mut ui = ui();
        ui.words = [("notes.title", "Notizen"), ("notes.text", "Wort"), ("notes.of", "Von {name}")].map(|(key, words)| (key.to_string(), words.to_string())).into();
        assert_eq!(ui.add("", &[file("pages", "notes", "## content\n- button: {notes.title}\n")]), Vec::<String>::new());
        assert_eq!(ui.pages.last().unwrap().placed[0].data, [("label".to_string(), "Notizen".to_string())]);
        assert_eq!(ui.add("", &[file("pages", "more", "## content\n- button: A\n- button: {notes.titel}\n")]), ["pages/more.md, line 3: `{notes.titel}`: no word has this key in `ui/words/`"]);
        // Words with a value inside are a record's in a component, and checked as if written there.
        let component = |line: &str| component("c.md", "c", &format!("One.\n## layout\n- button: {line}\n"), &ui.contracts, &ui.words).unwrap().layout[0].data[0].1.clone();
        assert_eq!([component("{notes.of}"), component("{name}"), component("{notes.text} more")], ["Von {name}", "{name}", "{notes.text} more"]);
    }

    #[test]
    fn a_themes_looks_are_checked() {
        let contracts = [button()];
        assert_eq!(looks("c.md", "Quiet.\n\n## looks\n- button: quiet\n", &contracts).unwrap(), [("button".to_string(), "quiet".to_string())]);
        assert_eq!(
            looks("c.md", "Wrong.\n\n## looks\n- button: loud\n- banner: big\n- button: quiet\n- button: primary\n\n## sizes\n", &contracts).unwrap_err(),
            [
                "c.md, line 4: `button`: write one of its looks (primary, quiet)",
                "c.md, line 5: `banner`: not an element",
                "c.md, line 7: `button` is here twice",
                "c.md, line 9: `## sizes`: a theme's components say only their looks and measures",
            ]
        );
    }

    /// Where a page's file is says what it is under: every page above it is
    /// there, and one saved while the app runs has none.
    #[test]
    fn a_page_in_a_folder_is_under_a_page() {
        let page = |name: &str| File { folder: "pages".into(), name: name.into(), text: "## content\n".into() };
        let add = |root: &str, names: &[&str]| Ui::default().add(root, &names.iter().map(|name| page(name)).collect::<Vec<_>>());
        assert!(add("ui/", &["a", "a/b", "a/b/c"]).is_empty());
        assert_eq!(add("ui/", &["a", "a/b/c"]), ["ui/pages/a/b/c.md: no page above it: write ui/pages/a/b.md"]);
        assert_eq!(add("", &["a/b"])[0], "pages/a/b.md: a page added while the app runs has no folder: a name without `/`");
    }

    /// The frame's list is a component for each record of an object, read
    /// as a page's line is: its ids start in the frame, and a component
    /// that names a value the object lacks is refused.
    #[test]
    fn the_frames_list_is_its_component_for_each_record_of_its_object() {
        let object = |values: &str| file("objects", "running", &format!("Running.\n## data\n{values}\n## source\n- app\n"));
        let line = file("components", "running-line", "A line.\n## layout\n- press: {name}\n  - call: open-running\n    - id: {id}\n");
        let press = file("elements", "press", PRESS);
        let mut ui = Ui::default();
        assert_eq!(ui.add("ui/", &[press.clone(), object("- name: text"), line.clone()]), Vec::<String>::new());
        let placed = frame_list("running", &ui).unwrap();
        let [list] = placed.as_slice() else { panic!("{placed:?}") };
        assert_eq!((list.id.as_str(), list.element.as_str()), ("frame/running/1", "running-line"));
        let shows = list.shows.as_ref().unwrap();
        assert_eq!((shows.object.as_str(), shows.layout[0].id.as_str(), shows.layout[0].element.as_str()), ("running", "{at}/1", "press"));
        assert_eq!(shows.layout[0].calls[0].1.with, [("id".to_string(), Given::Field("id".to_string()))]);

        // The object lacks what the component names: said, not drawn blank.
        let mut lacking = Ui::default();
        lacking.add("ui/", &[press, object("- title: text"), line.clone()]);
        let refused = frame_list("running", &lacking).unwrap_err();
        assert!(refused[0].contains("running-line cannot show running") && refused[0].contains("{name}: running has only title"), "{refused:?}");
        // Neither file there, and a name that is no list.
        assert_eq!(
            frame_list("running", &Ui::default()).unwrap_err(),
            ["ui/components/running-line.md: missing; the frame shows `running` with it", "ui/objects/running.md: missing; the frame shows `running` with it"]
        );
        assert_eq!(frame_list("pages", &ui).unwrap_err(), ["`pages`: not a list the frame draws from a component"]);
    }

    /// A pane's list is a component for each record of an object, as the
    /// frame's is, with ids that start where the app says; and a missing
    /// file is said, as is a value the object lacks.
    #[test]
    fn a_panes_list_is_its_component_for_each_record_of_its_object() {
        let object = |values: &str| file("objects", "pane-tabs", &format!("Tabs.\n## data\n{values}\n## source\n- app\n"));
        let line = file("components", "pane-tab", "A tab.\n## layout\n- press: {name}\n  - call: show-tab\n    - to: {id}\n");
        let press = file("elements", "press", PRESS);
        let mut ui = Ui::default();
        assert_eq!(ui.add("ui/", &[press.clone(), object("- name: text"), line.clone()]), Vec::<String>::new());
        let placed = listed("panes/tabs", "pane-tab", "pane-tabs", &ui).unwrap();
        let [list] = placed.as_slice() else { panic!("{placed:?}") };
        assert_eq!((list.id.as_str(), list.element.as_str(), list.region.as_str()), ("panes/tabs/1", "pane-tab", "content"));
        assert_eq!(list.shows.as_ref().unwrap().layout[0].id, "{at}/1");
        let mut lacking = Ui::default();
        lacking.add("ui/", &[press, object("- title: text"), line]);
        assert!(listed("panes/tabs", "pane-tab", "pane-tabs", &lacking).unwrap_err()[0].contains("pane-tab cannot show pane-tabs"));
        assert_eq!(
            listed("panes/tabs", "pane-tab", "pane-tabs", &Ui::default()).unwrap_err(),
            ["ui/components/pane-tab.md: missing; a pane of the workspace shows `pane-tabs` with `pane-tab`", "ui/objects/pane-tabs.md: missing; a pane of the workspace shows `pane-tabs` with `pane-tab`"]
        );
    }

    /// One value is changed in place only where there is one record to
    /// change, and only a value it has.
    #[test]
    fn a_change_names_a_value_of_the_only_record() {
        let mut ui = ui();
        let files = [
            file("elements", "change", "Changes it.\n## data\n- value: value\n"),
            file("objects", "settings", "The settings.\n## data\n- shelf: one of shelves\n- note: text\n## source\n- app: one\n"),
        ];
        assert!(ui.add("", &files).is_empty());
        let read = |line: &str| super::page("home.md", "home", &format!("## content\n- change: {line}\n"), &ui);
        let page = read("settings.shelf").unwrap();
        let fills = page[0].fills.as_ref().unwrap();
        assert_eq!((fills.object.as_str(), fills.fields[0].offers.as_ref().unwrap().0.as_str()), ("settings", "shelves"));
        assert_eq!(read("settings.colour").unwrap_err(), ["home.md, line 2: `settings.colour`: write `settings.` and one of its values (shelf, note)"]);
        assert!(read("things.title").unwrap_err()[0].contains("`things` has many records"));
        assert!(read("lost.title").unwrap_err()[0].contains("`lost` is not an object"));
    }
}
