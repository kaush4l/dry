//! A chat's reply: plain words, or lines that draw elements, written as a
//! page's are (`- slider: Volume`). The one place a reply is read, and the
//! one that writes what a model is told about it (`brief`, `guide`).
//!
//! ```text
//!   the model's words ──► marked: which lines are elements ──► outline ──► check::reply ──► Reply
//!                              │ none: it is plain words                       │
//!                              └─► never a mistake                             └─► mistakes, a sentence each
//! ```
//!
//! A line opens elements only when it names one, in small letters, as our
//! files do: `- slider: Volume`. So a list a model writes for a person
//! ("- Bread", "- Note: buy milk") stays the words it is.
//!
//! What a small model gets wrong around the lines is forgiven here (a fence
//! around them, a `## content` over them, `\n` written as two letters, any
//! number of spaces in); what is on a line is checked as a page's is.

use std::fmt::Write as _;
use std::sync::{Arc, PoisonError, RwLock};

pub use super::chart::cells;
use super::chart::{self, Chart};
use super::check::{self, Contract, FORM, Holds, Inside, Kind, Own, Placed, SAY, Value, ValueKind};
use super::{Call, Data, Node, Ui, Words, fill, outline};

/// What a reply may show, in the order a model is told of it. The one
/// place that says so: an element not named here is in no reply, so one
/// added to `ui/elements/` is closed to a model until it is named. Left
/// out is what shows the app and not an answer (a terminal, a page's
/// title), what keeps something (a form of an object), what covers the
/// chat (a dialog), what turns pages a reply has none of (pagination),
/// what only a pointer finds (a tooltip), and what is another way to do
/// one of these.
pub const IN_A_REPLY: [&str; 27] = [
    "label", "image", "link", "tag", "table", "chart", "description-list", "alert", "progress", "separator", "clipboard", "card", "row", "grid", "tab", "accordion",
    "collapsible", "slider", "input", "radio", "select", "switch", "checkbox", "stepper", "rating", "color-picker", "button",
];

/// In a button of a mockup: the screen it goes to. And how such a button
/// says so to whoever draws it.
const SHOWS: &str = "shows";
pub const GOES: &str = "→ ";

/// What the person keeps, as the app read it last: a reply may show it and add
/// to it, wherever it is read. Nothing, until the app says so.
static KEPT: RwLock<Option<Arc<Own>>> = RwLock::new(None);

/// Every time the app reads its state.
pub fn keep(ui: &Ui) {
    *KEPT.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(Own::of(&ui.read, &fill::SHIPPED)));
}

pub(super) fn kept() -> Arc<Own> {
    KEPT.read().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_default()
}

/// Whether the element with this id shows what the person keeps, by a component
/// of theirs: it acts as on a page, and is not the model's.
pub fn is_kept(id: &str) -> bool {
    id.contains(fill::KEPT)
}

/// What the person keeps, a line for a model: each object with how many there are,
/// what shows it and its values. Empty when they keep nothing.
pub fn told_of(ui: &Ui, data: &Data) -> String {
    let own = Own::of(&ui.read, &fill::SHIPPED);
    let each = own.objects.iter().take(MOST_TOLD).map(|object| {
        let shown = own.that_show(&object.name, &ui.read).first().map(|component| format!(", shown by {component}")).unwrap_or_default();
        let of_a_kind = |value: &Value| if value.kind == ValueKind::Text { value.name.clone() } else { format!("{} ({})", value.name, value.kind.written()) };
        let values: Vec<String> = object.values.iter().map(of_a_kind).collect();
        format!("{}: {}{shown}, with {}", object.name, data.records(&object.name).len(), values.join(", "))
    });
    let mut told: Vec<String> = each.collect();
    let left = own.objects.len().saturating_sub(MOST_TOLD);
    told.extend((left > 0).then(|| format!("and {left} more")));
    if let Some(object) = own.objects.first() {
        let shows = own.that_show(&object.name, &ui.read).first().map(|component| format!("`- {component}: {0}` shows them (`- only:` and `- order:` inside, as on a page) and ", object.name)).unwrap_or_default();
        told.push(format!("In a reply {shows}`- {FORM}: {0}` lets the person add one; `{{count {0}}}` in its words counts them. app.create({0}, a-name, text) keeps one, its text a line for each value: `{1}: ...`", object.name, object.values[0].name));
    }
    told.join("; ")
}

/// The most objects a model is told of by name in every prompt.
const MOST_TOLD: usize = 12;

/// A reply, read and checked. `fill` makes what is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    /// As the model wrote it.
    text: String,
    pieces: Vec<Piece>,
    placed: Vec<Placed>,
    /// Each control by the name a `say` calls it, and its place in `everything`.
    controls: Vec<(String, Placed)>,
}

/// One piece of a reply, in the order written.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Words(String),
    /// The element at this place in `placed`.
    Element(usize),
}

/// A reply as it is drawn in one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Filled {
    pub shown: Vec<Shown>,
    /// What the person sets, by the name a button's `say` calls it.
    pub controls: Vec<(Words, Node)>,
}

/// One thing in a reply, under the one before.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Words(Words),
    Element(Node),
}

impl Reply {
    /// Read what a model wrote. `Err`: it shows elements, and has mistakes,
    /// each a sentence the model can act on.
    pub fn read(text: &str) -> Result<Reply, Vec<String>> {
        Reply::read_with(text, &kept())
    }

    /// The same, by what this state keeps, whichever the program read since: in
    /// one program several may be read, each test its own.
    pub fn read_of(text: &str, ui: &Ui) -> Result<Reply, Vec<String>> {
        Reply::read_with(text, &Own::of(&ui.read, &fill::SHIPPED))
    }

    fn read_with(text: &str, own: &Own) -> Result<Reply, Vec<String>> {
        Reply::read_as(text, false, own)
    }

    /// Read a screen of an app that is only drawn yet (a mockup): the same
    /// elements, but its buttons speak to nobody. One with `shows: add` says
    /// `→ add`, for whoever draws it to go there; another says its label. No
    /// button is added.
    pub fn screen(text: &str) -> Result<Reply, Vec<String>> {
        let line = |line: &str| match item(line) {
            Some((SHOWS, Some(screen))) => format!("{}- {SAY}: {GOES}{screen}", " ".repeat(indent(line))),
            _ => line.to_string(),
        };
        Reply::read_as(&dashed(text).lines().map(line).collect::<Vec<_>>().join("\n"), true, &Own::default())
    }

    fn read_as(text: &str, is_a_screen: bool, own: &Own) -> Result<Reply, Vec<String>> {
        let written = unescaped(text);
        let lines: Vec<&str> = written.lines().collect();
        let marks = marked(&lines, own);
        let mut placed = elements(&lines, &marks, own)?;
        placed.iter_mut().for_each(select_its_label);
        let controls = controls(&placed);
        if !is_a_screen && !controls.is_empty() && speaking(&placed) == 0 {
            placed.push(send(placed.len()));
        }
        let all = if is_a_screen { String::new() } else { all_that_is_set(&placed) };
        if !is_a_screen && speaking(&placed) == 1 {
            placed.iter_mut().for_each(|one| say_the_rest(one, &controls));
        }
        placed.iter_mut().for_each(|one| say_its_label(one, &all));
        let problems = [unknown_names(&placed, &controls), uneven_tables(&placed), unknown_pictures(&placed), unknown_values(&placed)].concat();
        if !problems.is_empty() {
            return Err(problems);
        }
        // Plain words are kept to the letter.
        let pieces = if placed.is_empty() { vec![Piece::Words(text.to_string())] } else { pieces(&lines, &marks, &placed) };
        Ok(Reply { text: text.to_string(), pieces, placed, controls })
    }

    /// As the model wrote it.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Its words, for whoever says them aloud: what the model wrote around
    /// the elements, and what the ones that only tell say. A control's
    /// label is for the eye.
    pub fn spoken(&self) -> String {
        let said = self.pieces.iter().map(|piece| match piece {
            Piece::Words(words) => words.clone(),
            Piece::Element(at) => words_in(&self.placed[*at]).join("\n\n"),
        });
        said.collect::<Vec<_>>().join("\n\n")
    }

    /// Whether it is only words.
    pub fn is_plain(&self) -> bool {
        self.placed.is_empty()
    }

    /// What the person can set in it: each control's name, as a `say` has
    /// it in braces, and the words it goes by.
    pub fn controls(&self) -> Vec<(&str, &str)> {
        self.controls.iter().filter_map(|(name, one)| Some((name.as_str(), words_of(one)?))).collect()
    }

    /// Every screen its buttons go to, of one read as a screen.
    pub fn goes_to(&self) -> Vec<&str> {
        check::everything(&self.placed).into_iter().filter_map(|one| given(one, SAY)?.strip_prefix(GOES)).collect()
    }

    /// Every call of a tool its buttons make: whether a model may make it
    /// is the app's to say, which knows the tools.
    pub fn calls(&self) -> Vec<Call> {
        fill::own_calls(&self.placed)
    }

    /// Whether it shows, adds to or counts what the person keeps: what is drawn is
    /// then another when that is.
    pub fn is_of_kept(&self) -> bool {
        check::everything(&self.placed).iter().any(|one| one.shows.is_some() || one.fills.is_some() || !one.counts.is_empty())
    }

    /// What is drawn, for a reply shown at `at`: every id starts with it,
    /// so two replies keep what is set in each apart.
    pub fn fill(&self, at: &str) -> Filled {
        self.fill_with(at, &Data::default())
    }

    /// The same, with what the person keeps now in it.
    pub fn fill_with(&self, at: &str, data: &Data) -> Filled {
        let shown = self.pieces.iter().flat_map(|piece| match piece {
            Piece::Words(words) => vec![Shown::Words(words.as_str().into())],
            Piece::Element(place) => fill::reply(&self.placed[*place], at, data).into_iter().map(Shown::Element).collect(),
        });
        let controls = self.controls.iter().flat_map(|(name, placed)| {
            let made = fill::reply(placed, at, data);
            made.into_iter().map(|node| (Words::from(name.as_str()), node))
        });
        Filled { shown: shown.collect(), controls: controls.collect() }
    }
}

/// What an element, and those inside it, tell in words.
fn words_in(placed: &Placed) -> Vec<String> {
    // (What the person keeps is theirs to read: how many there are, only the app knows.)
    if placed.shows.is_some() || placed.fills.is_some() {
        return Vec::new();
    }
    let rows = || placed.parts.iter().map(|row| row.words.as_str());
    let columns = || given(placed, "columns").unwrap_or_default();
    match placed.element.as_str() {
        "chart" => return Chart::read(columns(), rows()).map(|chart| vec![chart.said().join("\n")]).unwrap_or_default(),
        "table" => return vec![table_said(columns(), rows())],
        _ => {}
    }
    let is_words = ["label", "alert", "card"].contains(&placed.element.as_str()) && placed.look.as_deref() != Some("code");
    let own = placed.data.iter().filter(|_| is_words).map(|(_, words)| words.clone());
    own.chain(placed.elements.iter().flat_map(words_in)).chain(placed.parts.iter().flat_map(|part| &part.elements).flat_map(words_in)).collect()
}

/// A table in words, a line for each row.
fn table_said<'a>(columns: &str, rows: impl Iterator<Item = &'a str>) -> String {
    let head = cells(columns);
    let names: Vec<String> = head.iter().skip(1).map(|name| name.to_string()).collect();
    let title = (head.len() == 1).then(|| head[0].to_string());
    let row = |row: &str| {
        let cells = cells(row);
        chart::said(cells[0], &names, cells[1..].iter().copied())
    };
    title.into_iter().chain(rows.map(row)).collect::<Vec<_>>().join("\n")
}

/// What a line of a reply is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mark {
    Words,
    /// A line of an element, this many lines deep.
    Element(usize),
    /// A fence or a heading around elements: neither.
    Around,
}

/// `text` with `\n` written as two letters made a new line, when it has no
/// real one: some small models write a whole reply so.
pub(super) fn unescaped(text: &str) -> String {
    if text.trim().contains('\n') { text.to_string() } else { text.replace("\\n", "\n") }
}

/// What each line is.
pub(super) fn marked(lines: &[&str], own: &Own) -> Vec<Mark> {
    let mut marks = vec![Mark::Words; lines.len()];
    let mut at = 0;
    while at < lines.len() {
        if let Some(language) = lines[at].trim().strip_prefix("```") {
            let end = (at + 1..lines.len()).find(|&line| lines[line].trim() == "```").unwrap_or(lines.len());
            // A fence of another language is code to read, whatever is in it.
            let ours = ["", "md", "markdown"].contains(&language.trim());
            if !ours || !next(lines, at).is_some_and(|line| opens(lines, line, own) || heads(lines, line, own)) {
                at = end + 1;
                continue;
            }
            marks[at] = Mark::Around;
            if end < lines.len() {
                marks[end] = Mark::Around;
            }
            at += 1;
        } else if heads(lines, at, own) {
            marks[at] = Mark::Around;
            at += 1;
        } else if opens(lines, at, own) {
            at = block(lines, at, &mut marks);
        } else {
            at += 1;
        }
    }
    marks
}

/// Mark the elements that start at `from`, and give the line after them.
fn block(lines: &[&str], from: usize, marks: &mut [Mark]) -> usize {
    // How far in each line around this one is, so any number of spaces will do.
    let mut around: Vec<usize> = Vec::new();
    let mut end = from;
    for (at, line) in lines.iter().enumerate().skip(from) {
        if line.trim().is_empty() {
            continue;
        }
        let deep = indent(line);
        let top = deep <= indent(lines[from]);
        // At the top, a line that names nothing in small letters is the reply's words again.
        if line.trim().starts_with("```") || (top && !item(line).is_some_and(|(key, _)| is_path(key))) {
            break;
        }
        while around.last().is_some_and(|last| *last > deep) {
            around.pop();
        }
        if around.last() != Some(&deep) {
            around.push(deep);
        }
        marks[at] = Mark::Element(around.len() - 1);
        end = at;
    }
    end + 1
}

/// Whether the line is `## content` over elements: a page's heading, which
/// a reply needs not.
fn heads(lines: &[&str], at: usize, own: &Own) -> bool {
    lines[at].trim() == "## content" && next(lines, at).is_some_and(|line| opens(lines, line, own))
}

/// Whether elements start at this line: it names one that may be in a
/// reply, with its words or with lines inside; or it names, as our files
/// do, something there is none of, with an element inside (so the model
/// hears that there is none). A line inside a list of the reply's own
/// words opens nothing.
fn opens(lines: &[&str], at: usize, own: &Own) -> bool {
    let Some((key, value)) = item(lines[at]) else { return false };
    if !is_path(key) {
        return false;
    }
    let before = lines[..at].iter().rev().find(|line| !line.trim().is_empty());
    let in_words = indent(lines[at]) > 0 && before.is_some_and(|line| item(line).is_some_and(|(key, _)| !is_path(key)));
    if in_words {
        return false;
    }
    let inside = next(lines, at).filter(|&line| indent(lines[line]) > indent(lines[at]) && item(lines[line]).is_some());
    let element = key.split('.').next().unwrap_or_default();
    // (`- form: tax` may be a line of a list for the person.)
    let is_theirs = own.components.iter().any(|component| component.name == key) || (key == FORM && own.objects.iter().any(|object| Some(object.name.as_str()) == value));
    match is_theirs || IN_A_REPLY.contains(&element) {
        true => value.is_some() || inside.is_some(),
        false => inside.is_some_and(|line| opens(lines, line, own)),
    }
}

/// The next line that is not blank.
fn next(lines: &[&str], at: usize) -> Option<usize> {
    (at + 1..lines.len()).find(|&line| !lines[line].trim().is_empty())
}

/// A list line's key and value: `- slider: Volume`.
pub(super) fn item(line: &str) -> Option<(&str, Option<&str>)> {
    let item = line.trim().strip_prefix("- ")?;
    match item.split_once(':') {
        Some((key, value)) => Some((key.trim(), Some(value.trim()).filter(|value| !value.is_empty()))),
        None => Some((item.trim(), None)),
    }
}

/// Whether a key is one of our files': `button.quiet`, in small letters.
pub(super) fn is_path(key: &str) -> bool {
    key.split('.').all(outline::is_name)
}

/// How far in a line is; a tab counts as two spaces.
pub(super) fn indent(line: &str) -> usize {
    line.chars().take_while(|letter| letter.is_whitespace()).map(|letter| if letter == '\t' { 2 } else { 1 }).sum()
}

/// The elements on the lines marked so, checked as a page's are. The
/// numbers in a problem are the reply's own lines.
fn elements(lines: &[&str], marks: &[Mark], own: &Own) -> Result<Vec<Placed>, Vec<String>> {
    // The lines between are blank, so every line keeps its number: one
    // more, for the heading an outline starts with.
    let mut text = String::from("## content\n");
    for (line, mark) in lines.iter().zip(marks) {
        if let Mark::Element(depth) = mark {
            let _ = write!(text, "{}{}", "  ".repeat(*depth), line.trim());
        }
        text.push('\n');
    }
    let mut read = outline::read(&text);
    if !read.problems.is_empty() {
        return Err(read.problems.iter().map(|(number, problem)| format!("the reply, line {}: {problem}", number - 1)).collect());
    }
    let mut found = read.sections.remove(0).lines;
    found.iter_mut().for_each(tidied);
    check::reply(&found, &IN_A_REPLY, &fill::SHIPPED, own)
}

/// Take the heading's line off a line's number, and leave out a key with
/// nothing after it (`- value:`): it says nothing.
fn tidied(line: &mut outline::Line) {
    line.number -= 1;
    called_by_its_words(line);
    line.inside.retain(|inner| inner.value.is_some() || !inner.inside.is_empty() || IN_A_REPLY.contains(&inner.key.as_str()));
    line.inside.iter_mut().for_each(tidied);
}

/// A rating's own words are its stars and a select's the one picked, but a
/// model calls one by its name, as every other control is called:
/// `- rating: How was it?`. Those words are then its label.
fn called_by_its_words(line: &mut outline::Line) {
    let first = match line.key.as_str() {
        "rating" => "0",
        "select" => "",
        _ => return,
    };
    let given = line.inside.iter().position(|inner| ["value", "stars"].contains(&inner.key.as_str()));
    let is_number = line.value.as_deref().is_none_or(|words| words.parse::<f32>().is_ok());
    if given.is_none() && (first.is_empty() || is_number) {
        return;
    }
    let value = given.map(|at| line.inside.remove(at)).and_then(|inner| inner.value).unwrap_or(first.to_string());
    if let Some(words) = line.value.replace(value) {
        line.inside.push(outline::Line { key: "label".to_string(), value: Some(words), word: None, number: line.number, inside: Vec::new() });
    }
}

/// The reply in the order written: its words, and its elements by their line.
fn pieces(lines: &[&str], marks: &[Mark], placed: &[Placed]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut words: Vec<&str> = Vec::new();
    let said = |words: &mut Vec<&str>, pieces: &mut Vec<Piece>| {
        let text = words.join("\n").trim_matches('\n').trim_end().to_string();
        if !text.is_empty() {
            pieces.push(Piece::Words(text));
        }
        words.clear();
    };
    for (at, line) in lines.iter().enumerate() {
        if marks[at] == Mark::Words {
            words.push(line);
        } else if let Some(place) = placed.iter().position(|one| one.number == at + 1) {
            said(&mut words, &mut pieces);
            pieces.push(Piece::Element(place));
        }
    }
    said(&mut words, &mut pieces);
    // The button that `send` made is on no line, and comes last.
    pieces.extend(placed.iter().position(|one| one.number == 0).map(Piece::Element));
    pieces
}

/// How many of the buttons say something back: all but those that call a tool.
fn speaking(placed: &[Placed]) -> usize {
    check::everything(placed).iter().filter(|one| one.element == "button" && one.calls.is_empty()).count()
}

/// The button a reply gets when the person can set something in it and
/// the model wrote none: without it, what they set would reach nobody.
fn send(before: usize) -> Placed {
    Placed {
        id: format!("{{at}}/{}", before + 1),
        region: "content".to_string(),
        element: "button".to_string(),
        data: vec![("label".to_string(), "Send".to_string())],
        look: Some("primary".to_string()),
        size: Some("medium".to_string()),
        ..Placed::default()
    }
}

/// A select's own words are the one picked at first; words that are none of
/// its options are what it is called: `- select: Topping`.
fn select_its_label(one: &mut Placed) {
    one.elements.iter_mut().for_each(select_its_label);
    if one.element != "select" || given(one, "label").is_some() {
        return;
    }
    let options: Vec<&str> = one.parts.iter().map(|part| part.words.as_str()).collect();
    for (name, words) in one.data.iter_mut().filter(|(name, _)| name == "value") {
        if !options.contains(&words.as_str()) {
            *name = "label".to_string();
        }
    }
}

/// A text that is all elements, each with the `- ` its line begins with: a model that writes nothing
/// but elements leaves it out (`label: Two`). In a reply it is not put there: those may be words.
pub fn dashed(text: &str) -> String {
    let line = |line: &str| {
        let (name, has_words) = line.split_once(':').map_or((line.trim_end(), false), |(name, _)| (name, true));
        let element = name.split('.').next().unwrap_or(name);
        let is_one = IN_A_REPLY.contains(&element) && (has_words || matches!(element, "row" | "grid"));
        if is_one { format!("- {line}") } else { line.to_string() }
    };
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// Everything the person can set, as a button says it: ` (Size: {Size})`.
fn all_that_is_set(placed: &[Placed]) -> String {
    let set: Vec<String> = check::everything(placed).into_iter().filter_map(words_of).map(|words| format!("{words}: {{{}}}", named(words))).collect();
    if set.is_empty() { String::new() } else { format!(" ({})", set.join(", ")) }
}

/// The only button of a reply that says anything says what is set in every control: one its
/// `say` names nowhere is said after it, or what the person set there
/// would be lost with nobody told.
fn say_the_rest(one: &mut Placed, controls: &[(String, Placed)]) {
    one.elements.iter_mut().for_each(|inner| say_the_rest(inner, controls));
    if one.element != "button" {
        return;
    }
    for (_, words) in one.data.iter_mut().filter(|(name, _)| name == SAY) {
        let names: Vec<String> = check::values_in(words).into_iter().map(named).collect();
        let left: Vec<String> = controls.iter().filter(|(name, _)| !names.contains(name)).filter_map(|(name, control)| Some(format!("{}: {{{name}}}", words_of(control)?))).collect();
        if !left.is_empty() {
            *words = format!("{words} ({})", left.join(", "));
        }
    }
}

/// A button told nothing to do says its label, so `- button: Yes` is an
/// answer, and `all` that is set beside it.
fn say_its_label(one: &mut Placed, all: &str) {
    one.elements.iter_mut().for_each(|inner| say_its_label(inner, all));
    if one.element != "button" || !one.calls.is_empty() || given(one, SAY).is_some() {
        return;
    }
    if let Some(label) = given(one, "label").map(str::to_string) {
        one.data.push((SAY.to_string(), format!("{label}{all}")));
    }
}

/// What a placed element was given as `name`.
fn given<'a>(one: &'a Placed, name: &str) -> Option<&'a str> {
    one.data.iter().find(|(datum, _)| datum == name).map(|(_, value)| value.as_str())
}

/// Every control with words of its own, by the name they give it.
fn controls(placed: &[Placed]) -> Vec<(String, Placed)> {
    check::everything(placed).into_iter().filter_map(|one| Some((named(words_of(one)?), one.clone()))).collect()
}

/// What the person can set something in: the element, the key that holds its words, and what one
/// without words goes by.
const CONTROLS: [(&str, &str, &str); 9] = [
    ("input", "hint", "Text"),
    ("slider", "label", "Number"),
    ("radio", "label", "Choice"),
    ("select", "label", "Choice"),
    ("switch", "label", "Switch"),
    ("checkbox", "label", "Switch"),
    ("stepper", "label", "Step"),
    ("rating", "label", "Rating"),
    ("color-picker", "label", "Color"),
];

/// The words a control goes by: its own, or for one with none, what it is.
/// None for what is no control.
fn words_of(one: &Placed) -> Option<&str> {
    let (_, datum, unnamed) = CONTROLS.iter().find(|(name, ..)| *name == one.element)?;
    Some(given(one, datum).unwrap_or(unnamed))
}

/// Whether the person can set something in an element of this name.
pub(super) fn is_a_control(element: &str) -> bool {
    CONTROLS.iter().any(|(name, ..)| *name == element)
}

/// Every table whose lines do not have the same cells: a sentence each.
fn uneven_tables(placed: &[Placed]) -> Vec<String> {
    let mut problems = Vec::new();
    for one in check::everything(placed).into_iter().filter(|one| one.element == "table") {
        let named = cells(given(one, "columns").unwrap_or_default()).len();
        // One name is the table's title, over rows with cells of their own.
        let columns = if named > 1 { named } else { one.parts.first().map_or(1, |row| cells(&row.words).len()) };
        if columns < 2 {
            problems.push(format!("the reply, line {}: a table has two columns or more, with ` | ` between them, and so between a row's cells", one.number));
        } else if let Some(row) = one.parts.iter().find(|row| cells(&row.words).len() != columns) {
            problems.push(format!("the reply, line {}: the table has {columns} columns and the row `{}` has {} cells", one.number, row.words, cells(&row.words).len()));
        }
    }
    problems
}

/// Every control that begins with what cannot be set in it: a sentence each.
fn unknown_values(placed: &[Placed]) -> Vec<String> {
    let mut problems = Vec::new();
    for one in check::everything(placed) {
        let Some(value) = given(one, "value") else { continue };
        let offers: Vec<&str> = one.parts.iter().map(|part| part.words.as_str()).collect();
        let why = match one.element.as_str() {
            "radio" | "stepper" if !offers.contains(&value) => format!("`{value}` is none of its {}", offers.join(", ")),
            "color-picker" if crate::Rgba::parse(value).is_none() => format!("`{value}` is no color: write it as #112233"),
            _ => continue,
        };
        problems.push(format!("the reply, line {}: {}: {why}", one.number, one.element));
    }
    problems
}

/// Every image whose source is no picture the app could show.
fn unknown_pictures(placed: &[Placed]) -> Vec<String> {
    let images = check::everything(placed).into_iter().filter(|one| one.element == "image");
    images.filter_map(|one| Some(format!("the reply, line {}: {}", one.number, Picture::of(given(one, "source")?).err()?))).collect()
}

/// Where an image's picture is, from what its `source` says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture<'a> {
    /// One a theme ships: its bytes.
    Shipped(&'static [u8]),
    /// Carried by the address itself: a `data:image/...` address.
    Carried(&'a str),
    /// A drawing written out: `<svg ...>`.
    Drawn(&'a str),
    /// On the web, at this host.
    Web { address: &'a str, host: &'a str },
}

impl Picture<'_> {
    /// Read a source, or say what one is.
    pub fn of(source: &str) -> Result<Picture<'_>, String> {
        if source.starts_with("data:image/") {
            return Ok(Picture::Carried(source));
        }
        if source.starts_with("<svg") {
            return Ok(Picture::Drawn(source));
        }
        if let Some((_, rest)) = source.split_once("://").filter(|(scheme, _)| ["https", "http"].contains(scheme)) {
            let end = rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len());
            // What is before an `@` is a name to sign in with, and may be
            // written to look like the host.
            let host = rest[..end].rsplit('@').next().unwrap_or_default();
            let plain = !host.is_empty() && source.bytes().all(|byte| byte.is_ascii_graphic());
            return if plain { Ok(Picture::Web { address: source, host }) } else { Err(format!("`{source}` is not an address on the web")) };
        }
        let mut shipped = crate::SHIPPED.iter().flat_map(|theme| theme.pictures);
        let found = shipped.find(|(file, _)| *file == source || file.split('.').next() == Some(source));
        found.map(|(_, bytes)| Picture::Shipped(bytes)).ok_or_else(|| {
            format!("`{source}` is no picture: write its https:// address, or draw it as `data:image/svg+xml,<svg ...>`")
        })
    }
}

/// The name words give a control: `How loud?` is `how-loud`.
pub fn named(words: &str) -> String {
    let letters = words.to_lowercase();
    letters.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join("-")
}

/// `words`, with what each name in braces stands for in its place.
/// `value` is given the control's name.
pub fn said(words: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let (mut said, mut rest) = (String::new(), words);
    // From the left, and what is put in is not looked at again: the person
    // may have typed a brace.
    while let Some((before, from_name)) = rest.split_once('{') {
        said.push_str(before);
        let found = from_name.split_once('}').and_then(|(name, after)| Some((value(&named(name))?, after)));
        let Some((value, after)) = found else {
            said.push('{');
            rest = from_name;
            continue;
        };
        said.push_str(&value);
        rest = after;
    }
    said + rest
}

/// Every name a `say` has in braces that no control has, or that two have,
/// and every button told two things to do: a sentence each.
fn unknown_names(placed: &[Placed], controls: &[(String, Placed)]) -> Vec<String> {
    let mut problems = Vec::new();
    for one in check::everything(placed) {
        let Some(words) = given(one, SAY) else { continue };
        let mut problem = |why: String| problems.push(format!("the reply, line {}: {why}", one.number));
        if !one.calls.is_empty() {
            problem(format!("a button does one thing: `call` or `{SAY}`, not both"));
        }
        for name in check::values_in(words) {
            let names: Vec<String> = controls.iter().map(|(name, _)| format!("{{{name}}}")).collect();
            match controls.iter().filter(|(known, _)| *known == named(name)).count() {
                1 => {}
                0 if names.is_empty() => problem(format!("`{{{name}}}`: nothing here is set by the person; a slider, input, radio, select, switch or the like is")),
                0 => problem(format!("`{{{name}}}`: no control has that label; there is {}", names.join(", "))),
                _ => problem(format!("`{{{name}}}`: two controls have that label: give each its own")),
            }
        }
    }
    problems
}

/// The example a model is shown. A test reads it as a reply.
const EXAMPLE: &str = "\
How loud should it be?
- slider: Volume
  - max: 10
  - value: 4
- table: Day | Rain
  - row: Monday | 4 mm
- button: Set it
  - say: Set the volume to {volume}
";

/// What the `reply` tool says of itself, in every prompt: how a line is
/// written, and the few elements used most. The rest are in `guide`.
pub fn brief() -> String {
    format!(
        "A reply is plain words, or words and elements, when the person is to set, pick, compare or see something. \
         An element is a line `- name: value`, its keys on the lines under it, two spaces in:\n{EXAMPLE}\
         You hear a button when it is pressed: its `{SAY}`, or its label. So a yes or no question is two buttons."
    )
}

/// Every element a reply may hold, each with its keys, from the elements'
/// own files.
pub fn guide() -> String {
    let mut out = String::from("Leave out a key you do not need.\n\n");
    for name in IN_A_REPLY {
        if let Some(contract) = fill::SHIPPED.contracts.iter().find(|contract| contract.name == name) {
            out.push_str(&told(contract));
        }
    }
    let _ = write!(
        out,
        "\nA button's `{SAY}` holds what the person set, by the control's label in braces: {{volume}} is what is set in the control named Volume. It is all you are told, so it names what it answers: `{{Answer}} for question 2`. \
         Words with nothing to set, facts and code stay plain words.\n"
    );
    out
}

/// One element in the guide, written as it is in a reply: its line and
/// what it is, its looks, then its keys.
fn told(contract: &Contract) -> String {
    let about = contract.about.split_once(". ").map_or(contract.about.as_str(), |(first, _)| first).trim_end_matches('.');
    let first = contract.data.first().map(|datum| format!(": {}", datum.name)).unwrap_or_default();
    let looks: Vec<String> = contract.looks.iter().skip(1).map(|look| format!("{}.{look}", contract.name)).collect();
    let looks = if looks.is_empty() { String::new() } else { format!(" (or {})", looks.join(", ")) };
    let mut told = format!("- {}{first}   # {about}{looks}\n", contract.name);
    for datum in contract.data.iter().skip(1) {
        let takes = match datum.kind {
            // A tool is the app's, and a model is told of those it may call
            // where its own tools are; `say` brings a press back to it.
            Kind::Tool => continue,
            Kind::Number | Kind::OptionalNumber => "number",
            Kind::YesNo => "yes or no",
            _ => "words",
        };
        let _ = writeln!(told, "  - {}: {takes}", datum.name);
    }
    match &contract.holds {
        Holds::Nothing => {}
        Holds::Elements => told.push_str("  - (elements)\n"),
        Holds::Parts { part, inside } => {
            let _ = writeln!(told, "  - {part}: words");
            if *inside == Inside::Elements {
                told.push_str("    - (elements)\n");
            }
        }
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Element;

    fn words(reply: &Reply) -> Vec<String> {
        let words = |shown: Shown| match shown {
            Shown::Words(words) => words.to_string(),
            Shown::Element(node) => format!("{:?}", node.element).split([' ', '{']).next().unwrap_or_default().to_string(),
        };
        reply.fill("m1").shown.into_iter().map(words).collect()
    }

    fn read(text: &str) -> Reply {
        Reply::read(text).unwrap_or_else(|problems| panic!("{text}\n{problems:?}"))
    }

    #[test]
    fn plain_words_stay_as_they_were_written() {
        let texts = [
            "Hello! How are you?",
            "  Two\n\nlines. ",
            "",
            "To buy:\n- Bread\n- Note: buy milk\n- Slider: a small burger\n  - with cheese",
            "- bread\n- milk\n- card",
            "Plan:\n- First\n  - label: is a word here\n- Second",
            "```yaml\n- label: x\n```",
            "```\nlet a = 1;\n```",
            "Write to C:\\new",
        ];
        for text in texts {
            let reply = read(text);
            assert!(reply.is_plain(), "{text}");
            assert_eq!(words(&reply), [text]);
        }
    }

    #[test]
    fn elements_are_read_and_their_ids_start_where_the_reply_is_shown() {
        let reply = read("- card: Sound\n  - slider: Volume\n    - max: 10\n    - value: 4\n- button: Set it\n  - say: Set it to {volume}\n");
        let filled = reply.fill("chat/7");
        let [Shown::Element(card), Shown::Element(button)] = &filled.shown[..] else { panic!("{filled:?}") };
        assert_eq!((&*card.id, &*button.id), ("chat/7/1", "chat/7/2"));
        let Element::Card { holds, .. } = &card.element else { panic!("{card:?}") };
        assert!(matches!(&holds[0].element, Element::Slider { label, min: None, max: Some(10.), step: None, value: Some(4.) } if &**label == "Volume"));
        assert!(matches!(&button.element, Element::Button { say: Some(say), call: None, .. } if &**say == "Set it to {volume}"));
        // The control a `say` names is the one on the screen.
        assert_eq!(filled.controls, [("volume".into(), holds[0].clone())]);
    }

    #[test]
    fn words_before_between_and_after_keep_their_places() {
        let reply = read("Here is one:\n\n- image: pebbles-light\n\nAnd a list:\n- Bread\n- progress: 40\nDone.");
        assert_eq!(words(&reply), ["Here is one:", "Image", "And a list:\n- Bread", "Progress", "Done."]);
    }

    #[test]
    fn what_a_small_model_puts_around_the_lines_is_forgiven() {
        let slider = ["Pick:", "Slider", "Button"];
        assert_eq!(words(&read("Pick:\n```\n- slider: Volume\n```")), slider);
        assert_eq!(words(&read("Pick:\n```markdown\n## content\n- slider: Volume\n  - max: 5\n```\n")), slider);
        assert_eq!(words(&read("Pick:\n## content\n- slider: Volume\n    - max: 5\n")), slider);
        assert_eq!(words(&read("Pick:\\n- slider: Volume\\n  - max: 5")), slider);
        assert_eq!(words(&read("Pick:\n- slider: Volume\n  - max: 5\n  - value:")), slider);
        assert_eq!(words(&read("Pick:\n\n  - slider: Volume\n\n     - max: 5\n     - min: 1")), slider);
    }

    #[test]
    fn a_mistake_is_said_with_the_replys_own_line() {
        let wrong = |text: &str| Reply::read(text).unwrap_err().join("\n");
        assert!(wrong("Hi.\n- slider: Volume\n  - colour: red").starts_with("the reply, line 3: slider takes no `colour` inside it (min, max, step, value)"));
        assert!(wrong("- graph: Sales\n  - label: Jan").starts_with("the reply, line 1: `graph`: not an element (label, image,"));
        assert!(wrong("- card: A\n  - terminal: sample").contains("line 2: `terminal`: not an element"));
        assert_eq!(wrong("- slider: Volume\n  - max: loud"), "the reply, line 2: `loud`: max is a number");
        assert_eq!(wrong("- slider: Volume\n  - max: 5\n  - value: 9"), "the reply, line 1: slider: value is 9, which is not from 0 to 5");
        assert_eq!(wrong("- slider: Volume\n  - value: 150"), "the reply, line 1: slider: value is 150, which is not from 0 to 100");
        assert_eq!(wrong("- link: Rust"), "the reply, line 1: link needs `address`");
        assert_eq!(wrong("- slider: Volume\n- button: Go\n  - say: To {loudness}"), "the reply, line 2: `{loudness}`: no control has that label; there is {volume}");
        assert!(wrong("- button: Go\n  - say: To {loudness}").contains("nothing here is set by the person"));
        assert!(wrong("- input: Name\n- input: name\n- button: Go\n  - say: I am {name}").contains("two controls have that label"));
        assert!(wrong("- button: Go\n  - say: Hi\n  - call: go-to\n    - to: home").contains("one thing"));
    }

    #[test]
    fn elements_written_without_their_dash_are_given_it() {
        let text = dashed("label.heading: Planets\nWords: two\nradio: Answer\n  - option: Mars\nrow\n  - button: Go\n- label: Two");
        assert_eq!(text, "- label.heading: Planets\nWords: two\n- radio: Answer\n  - option: Mars\n- row\n  - button: Go\n- label: Two");
        assert!(!Reply::screen("label: One").unwrap().is_plain());
    }

    #[test]
    fn a_button_told_nothing_says_its_label() {
        let reply = read("Shall I?\n- row\n  - button: Yes\n  - button.quiet: No\n");
        let Shown::Element(row) = &reply.fill("m").shown[1] else { panic!() };
        let Element::Row { holds } = &row.element else { panic!() };
        assert!(matches!(&holds[1].element, Element::Button { say: Some(say), .. } if &**say == "No"));
    }

    #[test]
    fn a_screens_buttons_go_to_another_or_say_their_label_and_none_is_added() {
        let screen = Reply::screen("- input: Name\n- button: Next\n  - shows: pay\n- button.quiet: Help").unwrap();
        assert_eq!(screen.goes_to(), ["pay"]);
        let says: Vec<String> = screen.fill("m").shown.iter().filter_map(|shown| match shown { Shown::Element(Node { element: Element::Button { say: Some(say), .. }, .. }) => Some(say.to_string()), _ => None }).collect();
        assert_eq!(says, ["→ pay", "Help"]);
        assert_eq!(Reply::screen("- input: Name").unwrap().fill("m").shown.len(), 1);
    }

    /// What is set always has a way back: a button with no `say` says it
    /// too, and a reply with no button at all is given one.
    #[test]
    fn what_can_be_set_can_always_be_sent() {
        let says = |text: &str| {
            let filled = read(text).fill("m");
            let Some(Shown::Element(Node { id, element: Element::Button { label, say: Some(say), .. }, .. })) = filled.shown.last() else { panic!("{filled:?}") };
            (id.to_string(), label.to_string(), say.to_string())
        };
        let of = |id: &str, label: &str, say: &str| (id.to_string(), label.to_string(), say.to_string());
        assert_eq!(says("- radio: Theme\n  - option: Light\n  - option: Dark"), of("m/2", "Send", "Send (Theme: {theme})"));
        assert_eq!(says("- select: Topping\n  - option: Ham\n  - option: Egg").2, "Send (Topping: {topping})");
        assert_eq!(says("- input: Name\n- input: Phone, or email\n- button: Go\n  - say: Book for {Name}").2, "Book for {Name} (Phone, or email: {phone-or-email})");
        assert_eq!(says("- input: Your name\n- switch: Loud\n- button: Greet me"), of("m/3", "Greet me", "Greet me (Your name: {your-name}, Loud: {loud})"));
    }

    /// Every control reaches the button, wherever it is held, and whether or
    /// not it was given a name.
    #[test]
    fn every_control_is_heard_inside_tabs_and_sections_too() {
        let reply = read(
            "- tab\n  - tab: Taste\n    - rating: How was it?\n    - checkbox: Again\n  - tab: Colour\n    - color-picker: Icing\n      - value: #112233\n\
             - accordion\n  - section: Way\n    - stepper\n      - step: Mix\n      - step: Bake\n- button: Send it",
        );
        let named: Vec<(&str, &str)> = reply.controls();
        assert_eq!(named, [("how-was-it", "How was it?"), ("again", "Again"), ("icing", "Icing"), ("step", "Step")]);
        let Some(Shown::Element(Node { element: Element::Button { say: Some(say), .. }, .. })) = reply.fill("m").shown.last().cloned() else { panic!() };
        assert_eq!(&*say, "Send it (How was it?: {how-was-it}, Again: {again}, Icing: {icing}, Step: {step})");
        let Element::Rating { stars, label } = &reply.fill("m").controls[0].1.element else { panic!() };
        assert_eq!((*stars, label.as_deref()), (0., Some("How was it?")));
    }

    #[test]
    fn a_control_begins_with_what_can_be_set_in_it() {
        let wrong = |text: &str| Reply::read(text).unwrap_err().join("\n");
        assert_eq!(wrong("- radio: Size\n  - value: Huge\n  - option: Small\n  - option: Large"), "the reply, line 1: radio: `Huge` is none of its Small, Large");
        assert_eq!(wrong("- color-picker: Icing\n  - value: pink"), "the reply, line 1: color-picker: `pink` is no color: write it as #112233");
        // A select's own words are its label once its value is said.
        let picked = read("- select: Size\n  - value: Large\n  - option: Small\n  - option: Large");
        assert!(matches!(&picked.fill("m").controls[0].1.element, Element::Select { value: Some(value), label: Some(label), .. } if &**value == "Large" && &**label == "Size"));
    }

    #[test]
    fn a_tables_rows_have_its_columns() {
        let wrong = |text: &str| Reply::read(text).unwrap_err().join("\n");
        assert!(read("- table: Phone | Price\n  - row: | Pixel | 799 |\n").fill("m").shown.len() == 1);
        assert!(read("- table: Day one\n  - row: 8:30 | Colosseum\n  - row: 1:00 | Lunch").fill("m").shown.len() == 1);
        assert!(wrong("- table: Phone, Price\n  - row: Pixel, 799").contains("line 1: a table has two columns or more, with ` | `"));
        assert!(wrong("- table: Phone | Price\n  - row: Pixel").contains("has 2 columns and the row `Pixel` has 1 cells"));
    }

    #[test]
    fn a_picture_is_one_the_app_could_show() {
        assert!(matches!(Picture::of("pebbles-light"), Ok(Picture::Shipped(bytes)) if !bytes.is_empty()));
        assert!(matches!(Picture::of("pebbles-light.jpg"), Ok(Picture::Shipped(_))));
        assert!(matches!(Picture::of("data:image/svg+xml,<svg/>"), Ok(Picture::Carried(_))));
        assert!(matches!(Picture::of("<svg/>"), Ok(Picture::Drawn(_))));
        let host = |source: &str| match Picture::of(source) {
            Ok(Picture::Web { host, .. }) => host.to_string(),
            other => format!("{other:?}"),
        };
        assert_eq!(host("https://example.org/cat.png?said=hello"), "example.org");
        // Who really answers, however the address is dressed.
        assert_eq!(host("https://good.example@evil.example/cat.png"), "evil.example");
        assert_eq!(host("https://evil.example\\@good.example/cat.png"), "evil.example");
        for source in ["cat.png", "file:///etc/hosts", "/Users/ada/cat.png", "https://", "https://a b/c", "data:text/html,hi"] {
            assert!(Picture::of(source).is_err(), "{source}");
        }
        assert!(Reply::read("- image: cat.png").unwrap_err()[0].starts_with("the reply, line 1: `cat.png` is no picture"));
    }

    #[test]
    fn what_was_set_is_put_where_its_name_is() {
        let value = |name: &str| (name == "how-loud").then(|| "7 {x}".to_string());
        assert_eq!(said("Set {How loud?} and {how-loud}, not {x}", &value), "Set 7 {x} and 7 {x}, not {x}");
        assert_eq!(said("Nothing", &value), "Nothing");
    }

    #[test]
    fn a_page_has_nobody_to_say_things_to() {
        let page = crate::ui::File { folder: "pages".into(), name: "a".into(), text: "## content\n- button: Hi\n  - say: Hi\n".into() };
        assert!(crate::ui::Ui::with(&[page], &crate::ui::LANGUAGES[0]).1[0].contains("a page has nobody to say it to"));
    }

    /// Short, all of it from the files, and what it shows is right.
    #[test]
    fn the_guide_is_short_names_every_element_and_its_example_reads() {
        let guide = guide();
        // About four letters to a token.
        assert!(guide.len() < 3100, "{} letters:\n{guide}", guide.len());
        let brief = brief();
        assert!(brief.len() < 700 && brief.contains(EXAMPLE), "{} letters:\n{brief}", brief.len());
        for name in IN_A_REPLY {
            assert!(guide.contains(&format!("\n- {name}")), "{name}: no such element in ui/elements/");
        }
        assert_eq!(words(&read(EXAMPLE)), ["How loud should it be?", "Slider", "Table", "Button"]);
    }

    #[test]
    fn a_chart_is_read_as_a_table_is_and_said_aloud_as_one() {
        let reply = read("- chart.lines: Month | Income | Costs\n  - row: January | $1,200 | $900\n  - row: February | $1,450 |");
        assert_eq!(words(&reply), ["Chart"]);
        assert_eq!(reply.spoken(), "January: Income $1,200, Costs $900\nFebruary: Income $1,450");
        let wrong = |text: &str| Reply::read(text).unwrap_err().join("\n");
        assert!(wrong("- chart: Month | Income\n  - row: January | high").contains("line 1: "), "{}", wrong("- chart: Month | Income\n  - row: January | high"));
    }

    /// What a person keeps: films, the card that shows them, and two records.
    fn films() -> (Ui, Data) {
        let file = |folder: &str, name: &str, text: &str| crate::ui::File { folder: folder.into(), name: name.into(), text: text.into() };
        let files = [
            file("objects", "films", "Films.\n## data\n- title: text\n- seen: yes or no\n"),
            file("components", "films-card", "One film.\n## layout\n- card: {title}\n  - setting: Seen\n    - change: films.seen\n  - dialog: Remove\n    - button: Remove\n      - call: remove\n"),
        ];
        let (ui, problems) = Ui::with(&files, &crate::ui::LANGUAGES[0]);
        assert!(problems.is_empty(), "{problems:?}");
        let record = |id: &str, title: &str, seen: &str| crate::Record { id: id.into(), values: vec![("title".into(), title.into()), ("seen".into(), seen.into())] };
        let data = Data::new(&ui, |place| if place.name == "films" { vec![record("films-1", "Heat", "yes"), record("films-2", "Alien", "no")] } else { Vec::new() });
        (ui, data)
    }

    #[test]
    fn a_reply_shows_what_the_person_keeps_and_a_form_that_adds_to_it() {
        let (ui, data) = films();
        let own = Own::of(&ui.read, &fill::SHIPPED);
        let read = |text: &str| Reply::read_with(text, &own);
        let reply = read("You have {these}:\n- grid\n  - films-card: films\n    - only: seen = no\n- label: {count films, seen = yes} seen\n- form: films\n  - button: Add").unwrap();
        assert!(reply.is_of_kept() && reply.calls().is_empty() && reply.controls().is_empty());
        let filled = reply.fill_with("chat/7", &data);
        let [Shown::Words(said), Shown::Element(grid), Shown::Element(count), Shown::Element(form)] = &filled.shown[..] else { panic!("{filled:?}") };
        assert_eq!(&**said, "You have {these}:");
        let Element::Grid { holds, .. } = &grid.element else { panic!("{grid:?}") };
        let [Node { id, element: Element::Card { title: Some(title), .. }, .. }] = &holds[..] else { panic!("{holds:?}") };
        assert!(&**title == "Alien" && id.starts_with("chat/7/1/1/1/kept:films-2/") && is_kept(id) && !is_kept(&form.id), "{id}");
        assert!(matches!(&count.element, Element::Label { text, .. } if &**text == "1 seen"), "{count:?}");
        let Element::Form { object: Some(keeps), .. } = &form.element else { panic!("{form:?}") };
        assert!(keeps.written().starts_with("save_data (place: films, values: title: chat/7/"), "{}", keeps.written());
        // Straight in the reply, there are as many as there are records.
        assert_eq!(read("- films-card: films").unwrap().fill_with("chat/7", &data).shown.len(), 2);
        assert_eq!(read("Look.\n- films-card: films").unwrap().spoken().trim(), "Look.");
    }

    #[test]
    fn a_reply_shows_nothing_that_the_person_does_not_keep() {
        let (ui, _) = films();
        let own = Own::of(&ui.read, &fill::SHIPPED);
        let wrong = |text: &str| Reply::read_with(text, &own).unwrap_err().join("\n");
        assert_eq!(wrong("- films-card: preferences"), "the reply, line 1: `preferences` is not an object: say what it shows, `- films-card: ...` (films)");
        assert!(wrong("- card: A\n  - form: preferences").contains("`preferences` is not an object (films)"));
        assert!(wrong("- card: A\n  - form\n    - field: Name\n      - input: Name").contains("a form adds to what the person keeps: `- form: films`"));
        // What an element of the page is, is still no element of a reply.
        assert!(wrong("- card: A\n  - dialog: B\n    - label: C").contains("`dialog`: not an element"));
        // A list for the person stays one, and where nothing is kept a form is none.
        assert!(Reply::read_with("- form: tax", &own).unwrap().is_plain());
        assert!(Reply::read_with("- card: A\n  - form: films", &Own::default()).unwrap_err()[0].contains("`form`: not an element"));
        // A screen that is only drawn keeps nothing.
        assert!(Reply::screen("- card: A\n  - films-card: films").is_err());
    }

    #[test]
    fn a_model_is_told_what_the_person_keeps_in_one_line() {
        let (ui, data) = films();
        assert_eq!(
            told_of(&ui, &data),
            "films: 2, shown by films-card, with title, seen (yes or no); In a reply `- films-card: films` shows them (`- only:` and `- order:` inside, as on a page) and `- form: films` lets the person add one; `{count films}` in its words counts them. app.create(films, a-name, text) keeps one, its text a line for each value: `title: ...`"
        );
        let (ui, _) = Ui::with(&[], &crate::ui::LANGUAGES[0]);
        assert_eq!(told_of(&ui, &Data::default()), "");
    }

    /// What a real model answered with this guide, each answer a file in
    /// the folder `DRY_REPLIES`; the guide is written there as `guide.txt`
    /// first. Run by hand: `cargo test -p dry-core answers -- --ignored --nocapture`.
    #[test]
    #[ignore = "reads a model's answers from a folder"]
    fn a_models_answers_in_a_folder() {
        let folder = std::path::PathBuf::from(std::env::var("DRY_REPLIES").expect("DRY_REPLIES names a folder"));
        std::fs::write(folder.join("guide.txt"), guide()).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|kind| kind == "md")).collect();
        files.sort();
        for path in files {
            let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            match Reply::read(&std::fs::read_to_string(&path).unwrap()) {
                Ok(reply) if reply.is_plain() => println!("{name}: plain"),
                Ok(reply) => println!("{name}: shows {}", words(&reply).join(" | ").replace('\n', " ")),
                Err(problems) => println!("{name}: WRONG {}", problems.join(" ; ")),
            }
        }
    }
}
