//! Turns a checked page into the elements the app draws, with the records
//! in it. Every page goes this one way: those `ui/pages/` ships and those
//! saved while the app runs. The build checks the shipped files and writes
//! only the element types and `element`, the one function that makes an
//! element from what a page gave it.

use std::sync::{Arc, LazyLock, Mutex};

use super::check::{self, Called, Contract, Fills, Given as Sent, Placed, Value, ValueKind};
use super::{Call, Change, Data, Element, Given, InputLook, LANGUAGES, Language, Node, Part, Size, Words, element};
use crate::{Record, Region};

/// `ui/` read, with the words of the first language where a file points at
/// one.
pub(super) static SHIPPED: LazyLock<check::Ui> = LazyLock::new(|| shipped(&LANGUAGES[0]));

/// `ui/` read, in `language`. Kept until another language, or another word
/// of the person's own, is asked for: every reload asks.
pub(super) fn shipped_in(language: &'static Language) -> check::Ui {
    static LAST: Mutex<Option<(&'static Language, check::Ui)>> = Mutex::new(None);
    if std::ptr::eq(language, &LANGUAGES[0]) {
        return SHIPPED.clone();
    }
    let mut last = LAST.lock().unwrap_or_else(|broken| broken.into_inner());
    match &*last {
        Some((known, ui)) if std::ptr::eq(*known, language) => ui.clone(),
        _ => last.insert((language, shipped(language))).1.clone(),
    }
}

/// The build checked every file, so none is refused here: every language
/// has every word, with the same places to fill in.
fn shipped(language: &Language) -> check::Ui {
    let file = |(folder, name, text): &(&str, &str, &str)| check::File { folder: folder.to_string(), name: name.to_string(), text: text.to_string() };
    let files: Vec<check::File> = super::UI_FILES.iter().map(file).collect();
    let mut ui = check::Ui { words: language.for_files(), ..Default::default() };
    let problems = ui.add("ui/", &files);
    assert!(problems.is_empty(), "the build checks ui/: {}", problems.join("\n"));
    ui
}

/// The routes a page names, as the app calls them.
pub(super) fn routes(routes: &[check::Route]) -> Vec<super::Route> {
    routes.iter().map(|route| super::Route { name: route.name.replace('-', "_").into(), call: call(&route.call, Scope::bare()) }).collect()
}

/// Every call the elements of `placed` make, as a press makes it; a
/// record's words are their names, `{title}`. A component's are its own, so
/// not among a page's.
pub(super) fn own_calls(placed: &[Placed]) -> Vec<Call> {
    check::everything(placed)
        .into_iter()
        .flat_map(|one| one.calls.iter().map(|(_, called)| called).chain(one.parts.iter().filter_map(|part| part.call.as_ref())))
        .map(|called| call(called, Scope::bare()))
        .collect()
}

/// One line for each route: `api: add_note: save_data (place: projects)`.
pub(super) fn route_lines(routes: &[super::Route]) -> Vec<String> {
    routes
        .iter()
        .map(|route| format!("api: {}: {}", route.name, route.call.written()))
        .collect()
}

impl Call {
    /// The call on one line: `save_data (place: projects)`.
    pub fn written(&self) -> String {
        let with: Vec<String> = self.with.iter().map(|(name, given)| format!("{name}: {}", words(given))).collect();
        if with.is_empty() { self.tool.to_string() } else { format!("{} ({})", self.tool, with.join(", ")) }
    }
}

/// What a fixed argument says, as a line shows it.
fn words(given: &Given) -> String {
    match given {
        Given::Words(words) | Given::Typed(words) => words.to_string(),
        Given::Lines(lines) => lines.iter().map(|(name, given)| format!("{name}: {}", words(given))).collect::<Vec<_>>().join(", "),
    }
}

/// One line for each element `placed` shows, as its file writes it, with
/// its region: `content: button.quiet: Add`.
pub(super) fn lines(placed: &[Placed]) -> Vec<String> {
    check::everything(placed)
        .into_iter()
        .map(|one| {
            let looks = SHIPPED.contracts.iter().find(|contract| contract.name == one.element).map(|contract| contract.looks.first());
            let look = one.look.as_ref().filter(|look| looks.flatten() != Some(*look)).map(|look| format!(".{look}")).unwrap_or_default();
            let object = one.shows.as_ref().map(|shows| &shows.object).or(one.fills.as_ref().map(|fills| &fills.object));
            let words = object.or_else(|| one.data.first().map(|(_, words)| words)).map(|words| format!(": {words}")).unwrap_or_default();
            let region = if one.region.is_empty() { "layout" } else { &one.region };
            let fields: Vec<&str> = one.fills.iter().flat_map(|fills| &fills.fields).map(|field| field.words.as_str()).collect();
            let fields = if fields.is_empty() { String::new() } else { format!(" ({})", fields.join(", ")) };
            let order = one.shows.iter().filter_map(|shows| shows.order.written()).map(|order| format!(", order: {order}"));
            let only = one.shows.iter().flat_map(|shows| &shows.only).map(|only| format!(", only: {}", only.written()));
            let shown: String = order.chain(only).collect();
            format!("{region}: {}{look}{words}{fields}{shown}", one.element)
        })
        .collect()
}

/// Everything filling needs at one point: the records, and, inside a
/// component, the record it shows and where it is put.
#[derive(Clone, Copy)]
struct Scope<'a> {
    data: &'a Data,
    /// The component's record; none on a page.
    record: Option<&'a Record>,
    /// What each of its records holds; nothing on a page.
    values: &'a [Value],
    /// Where the component is put: its elements' ids start with it.
    at: &'a str,
    /// The region the component is put in; a page's elements name theirs.
    region: Region,
}

impl Scope<'_> {
    /// Where there are no records at all.
    fn bare() -> Scope<'static> {
        static NONE: Data = Data(Vec::new());
        Scope { data: &NONE, record: None, values: &[], at: "", region: Region::Content }
    }
}

/// The elements one line of a chat's reply makes, shown at `at`, which their
/// ids start with: one, or as many as there are records of what it shows.
pub(super) fn reply(placed: &Placed, at: &str, data: &Data) -> Vec<Node> {
    list(std::slice::from_ref(placed), Scope { at, data, ..Scope::bare() })
}

/// In the id of every element a reply shows of what the person keeps: made by
/// a component of theirs, so it acts as it does on a page.
pub(crate) const KEPT: &str = "/kept:";

/// The elements `placed` makes, with `data` in them: a page's.
pub(super) fn page(placed: &[Placed], data: &Data) -> Vec<Node> {
    list(placed, Scope { data, ..Scope::bare() })
}

fn list(placed: &[Placed], scope: Scope) -> Vec<Node> {
    let mut held = Vec::new();
    for one in placed {
        add(one, scope, &mut held);
    }
    held
}

/// One element into `held`: none, once or more, as the record says.
fn add(placed: &Placed, scope: Scope, held: &mut Vec<Node>) {
    if let Some(shows) = &placed.shows {
        let records = shown(shows, scope.data);
        for record in &records {
            let around = id(placed, scope);
            let at = if scope.at.is_empty() { format!("{around}/{}", record.id) } else { format!("{around}{KEPT}{}", record.id) };
            let inside = Scope { record: Some(record), values: &shows.values, at: &at, region: region(&placed.region, scope.region), ..scope };
            held.extend(list(&shows.layout, inside));
        }
        if records.is_empty() {
            for one in &placed.elements {
                add(one, scope, held);
            }
        }
        return;
    }
    match own_value(placed, scope) {
        Some((name, ValueKind::List)) => {
            let record = scope.record.expect("a list value is a component's");
            for (index, item) in record.list(name).into_iter().enumerate() {
                held.push(node(placed, scope, Some((index, item))));
            }
        }
        Some((name, kind)) if kind.may_be_blank() => {
            if scope.record.and_then(|record| record.some(name)).is_some() {
                held.push(node(placed, scope, None));
            }
        }
        _ => {
            let made = node(placed, scope, None);
            // A box whose every element is left out would only be a gap.
            let is_empty = match &made.element {
                Element::Row { holds } | Element::Card { title: None, holds, .. } => holds.is_empty(),
                _ => false,
            };
            let is_a_gap = !placed.elements.is_empty() && is_empty;
            held.extend((!is_a_gap).then_some(made));
        }
    }
}

/// The records a list shows, in the order it shows them.
fn shown<'a>(shows: &check::Shows, data: &'a Data) -> Vec<&'a Record> {
    let mut records: Vec<&Record> = data.records(&shows.object).iter().filter(|record| are_so(&shows.only, record)).collect();
    shows.order.sort(&mut records, |record, value| record.words(value).to_string());
    records
}

fn are_so(only: &[check::Only], record: &Record) -> bool {
    only.iter().all(|one| one.holds(&record.words(&one.value.name)))
}

/// The value on an element's own line that says whether it is there, and
/// how many times: one that may be left out, or a list. Words around the only
/// value in them go with it.
fn own_value<'a>(placed: &Placed, scope: Scope<'a>) -> Option<(&'a str, &'a ValueKind)> {
    let first = contract(placed).data.first()?;
    let (_, words) = placed.data.iter().find(|(name, _)| *name == first.name)?;
    let find = |name: Option<&str>| scope.values.iter().find(|value| Some(value.name.as_str()) == name);
    if let Some(value) = find(field(words)) {
        return (value.kind.may_be_blank() || value.kind == ValueKind::List).then_some((value.name.as_str(), &value.kind));
    }
    // `Seen on {date}` says nothing without the date; what is pressed or holds others stays.
    let only_tells = matches!(contract(placed).holds, check::Holds::Nothing) && placed.calls.is_empty();
    let [name] = check::values_in(words)[..] else { return None };
    find(Some(name)).filter(|value| only_tells && value.kind.may_be_blank()).map(|value| (value.name.as_str(), &value.kind))
}

fn contract(placed: &Placed) -> &'static Contract {
    SHIPPED.contracts.iter().find(|contract| contract.name == placed.element).expect("a page is checked before it is drawn")
}

/// The name in a component's `{title}`, when that is all the words are.
/// Words with a value inside them (`Remove {title}?`) are not one name:
/// `with_values` fills those.
fn field(words: &str) -> Option<&str> {
    words.strip_prefix('{')?.strip_suffix('}').filter(|name| !name.contains(['{', '}']))
}

/// The region named `name`; in a component, which names none, `given`.
fn region(name: &str, given: Region) -> Region {
    match name {
        "header" => Region::Header,
        "left" => Region::Left,
        "content" => Region::Content,
        "right" => Region::Right,
        "footer" => Region::Footer,
        _ => given,
    }
}

/// An id with where its component is put in it.
fn id(placed: &Placed, scope: Scope) -> String {
    placed.id.replace("{at}", scope.at)
}

/// One element. `item`: it is one of a list, and these its index and words.
fn node(placed: &Placed, scope: Scope, item: Option<(usize, Words)>) -> Node {
    let made = Made { placed, scope, item: item.as_ref().map(|(_, words)| words.clone()) };
    let id = match &item {
        Some((index, _)) => format!("{}/{index}", id(placed, scope)),
        None => id(placed, scope),
    };
    Node { id: id.into(), region: region(&placed.region, scope.region), element: element(&made) }
}

/// One element being made: what its page gave it, where it is. `element`,
/// which the build writes, asks it for each value.
pub(crate) struct Made<'a> {
    placed: &'a Placed,
    scope: Scope<'a>,
    /// Its words, when it is one of a list.
    item: Option<Words>,
}

impl Made<'_> {
    /// The element's name.
    pub fn name(&self) -> &str {
        &self.placed.element
    }

    fn given(&self, name: &str) -> Option<&str> {
        self.placed.data.iter().find(|(datum, _)| datum == name).map(|(_, value)| value.as_str())
    }

    /// The record's value a component's `{title}` names; none on a page.
    fn record_value(&self, name: &str) -> Option<&str> {
        self.given(name).filter(|_| !self.scope.values.is_empty()).and_then(field)
    }

    /// Words it must have. `first`: the words on its own line.
    pub fn text(&self, name: &str, first: bool) -> Words {
        match (self.record_value(name), &self.item) {
            (Some(_), Some(item)) if first => item.clone(),
            (Some(value), _) => self.of_record(value).unwrap_or_default(),
            (None, _) => self.with_values(self.given(name).expect("a page is checked before it is drawn")),
        }
    }

    /// Words it may do without.
    pub fn some(&self, name: &str, first: bool) -> Option<Words> {
        match (self.record_value(name), &self.item) {
            (Some(_), Some(item)) if first => Some(item.clone()),
            (Some(value), _) => self.of_record(value),
            (None, _) => self.given(name).map(|words| self.with_values(words)),
        }
    }

    /// Words written in a component with a record's values inside them:
    /// in `Remove {name}?` the `{name}` becomes the record's name, and
    /// `{id}` its id. A value the record does not have becomes nothing. On
    /// a page there is no record: a count is filled in, `{count films}`, and
    /// any other brace is a letter.
    fn with_values(&self, words: &str) -> Words {
        if self.scope.record.is_none() {
            let count = |count: &check::Count| self.scope.data.records(&count.object).iter().filter(|record| are_so(&count.only, record)).count().to_string();
            return self.placed.counts.iter().fold(words.to_string(), |words, (written, counts)| words.replace(&format!("{{{written}}}"), &count(counts))).into();
        }
        if !words.contains('{') {
            return words.into();
        }
        let (mut filled, mut rest) = (String::new(), words);
        while let Some((before, from_name)) = rest.split_once('{') {
            let Some((name, after)) = from_name.split_once('}') else {
                // A brace that is never closed is written as it is.
                filled.push_str(before);
                filled.push('{');
                rest = from_name;
                continue;
            };
            filled.push_str(before);
            if let Some(value) = self.of_record(name) {
                filled.push_str(&value);
            }
            rest = after;
        }
        filled.push_str(rest);
        filled.into()
    }

    /// The record's words a component's `{title}` names; `{id}` is the
    /// record's id, which every record has and no object lists.
    fn of_record(&self, value: &str) -> Option<Words> {
        match value {
            "id" => Some(self.record().id.as_str().into()),
            _ if self.scope.values.iter().any(|known| known.name == value && known.kind == ValueKind::YesNo) => Some(self.record().some(value).unwrap_or("no".into())),
            _ => self.record().some(value),
        }
    }

    pub fn number(&self, name: &str) -> f32 {
        self.given(name).and_then(|value| value.parse().ok()).expect("a page is checked before it is drawn")
    }

    /// A number it may do without.
    pub fn some_number(&self, name: &str) -> Option<f32> {
        self.given(name).and_then(|value| value.parse().ok())
    }

    pub fn yes(&self, name: &str) -> bool {
        self.given(name) == Some("yes")
    }

    /// What a form's button does: keeps what is in its fields, in the
    /// record it changes or a new one. None when it fills nothing in.
    pub fn keeps(&self) -> Option<Call> {
        let fills = self.placed.fills.as_ref()?;
        let form = id(self.placed, self.scope);
        let record = self.filled(fills);
        let typed = fills.fields.iter().map(|field| (field.value.name.as_str(), Given::Typed(format!("{form}/{}", field.value.name).into())));
        // A record is kept whole, so what the form does not ask for goes back as it was.
        let as_was = fills.rest.iter().filter(|_| !fills.live).filter_map(|name| Some((name.as_str(), Given::Words(record?.some(name)?))));
        let values: Vec<(Words, Given)> = typed.chain(as_was).map(|(name, given)| (name.into(), given)).collect();
        let mut with: Vec<(Words, Given)> = vec![("place".into(), Given::Words(fills.object.as_str().into()))];
        with.extend(record.map(|record| ("id".into(), Given::Words(record.id.as_str().into()))));
        with.push(("values".into(), Given::Lines(values.into())));
        Some(Call { tool: "save_data".into(), with: with.into() })
    }

    /// The record a form changes: the one its component shows, or, on a
    /// page, an object's only one, whose id is the object's name
    /// (`preferences`). None when it adds one.
    fn filled(&self, fills: &Fills) -> Option<&Record> {
        match fills.changes {
            true => self.scope.record,
            false => self.scope.data.records(&fills.object).iter().find(|record| record.id == fills.object),
        }
    }

    /// The fields of a form that fills something in: each asked for as the
    /// object says: typed in a box, turned on or off, picked from a list or a
    /// calendar, or a folder chosen.
    fn fields(&self, fills: &Fills) -> Arc<[Part]> {
        let form = id(self.placed, self.scope);
        let record = self.filled(fills);
        let region = region(&self.placed.region, self.scope.region);
        let part = |field: &check::Field| {
            let now = record.and_then(|record| record.some(&field.value.name)).or_else(|| field.value.kind.usual().map(Words::from));
            let hint = field.value.hint.as_deref().map(Words::from);
            let element = match &field.offers {
                // (Kept before the value had this kind, it is shown as it is, to be mended.)
                None if now.as_deref().is_some_and(|now| field.value.kind.kept(now).is_err()) => Element::Input { hint, value: now, look: InputLook::Line },
                None => match field.value.kind {
                    ValueKind::Folder => Element::FolderPicker { hint, value: now },
                    ValueKind::YesNo => Element::Switch { label: None, on: now.as_deref().is_some_and(check::is_yes) },
                    ValueKind::Lines => Element::Input { hint, value: now, look: InputLook::Lines },
                    ValueKind::Number | ValueKind::OptionalNumber | ValueKind::NumberOr(_) => Element::Input { hint, value: now, look: InputLook::Number },
                    ValueKind::Date | ValueKind::OptionalDate => Element::Input { hint, value: now, look: InputLook::Date },
                    _ => Element::Input { hint, value: now, look: InputLook::Line },
                },
                Some((object, name)) => {
                    let option = |record: &Record| Part { words: record.words(name), call: None, holds: Arc::from([]) };
                    Element::Select { value: now, label: None, holds: self.scope.data.records(object).iter().map(option).collect() }
                }
            };
            let node = Node { id: format!("{form}/{}", field.value.name).into(), region, element };
            Part { words: field.words.as_str().into(), call: None, holds: Arc::from([node]) }
        };
        fills.fields.iter().map(part).collect()
    }

    /// The one value it changes at once: what it is picked or typed in, and
    /// the call that keeps it.
    pub fn change(&self) -> Change {
        let fills = self.placed.fills.as_ref().expect("a page is checked before it is drawn");
        let control = self.fields(fills)[0].holds[0].clone();
        Change { call: self.keeps().expect("it fills one in"), control: Arc::new(control) }
    }

    /// The tool it calls when `name` says so.
    pub fn call(&self, name: &str) -> Option<Call> {
        self.placed.calls.iter().find(|(datum, _)| datum == name).map(|(_, called)| call(called, self.scope))
    }

    /// Its look, by name. The build gave every element with looks one.
    pub fn look(&self) -> &str {
        self.placed.look.as_deref().expect("a page is checked before it is drawn")
    }

    pub fn size(&self) -> Size {
        match self.placed.size.as_deref() {
            Some("small") => Size::Small,
            Some("large") => Size::Large,
            _ => Size::Medium,
        }
    }

    /// The elements inside it.
    pub fn holds(&self) -> Arc<[Node]> {
        list(&self.placed.elements, self.scope).into()
    }

    /// Its parts, each with its words, call and elements.
    pub fn parts(&self) -> Arc<[Part]> {
        if let Some(fills) = &self.placed.fills {
            return self.fields(fills);
        }
        let part = |part: &check::PlacedPart| Part {
            // (A component's parts say what is written; a page's may count.)
            words: if self.scope.record.is_none() { self.with_values(&part.words) } else { part.words.as_str().into() },
            call: part.call.as_ref().map(|called| call(called, self.scope)),
            holds: list(&part.elements, self.scope).into(),
        };
        self.placed.parts.iter().map(part).collect()
    }

    fn record(&self) -> &Record {
        self.scope.record.expect("only a component shows a record's words")
    }
}

/// One call of a tool. A tool's name and its arguments' are Rust's:
/// `some-name` on a page is `some_name` to the app.
fn call(called: &Called, scope: Scope) -> Call {
    let with = called.with.iter().map(|(name, sent)| (Words::from(name.replace('-', "_")), given(sent, scope))).collect();
    Call { tool: called.tool.replace('-', "_").into(), with }
}

fn given(sent: &Sent, scope: Scope) -> Given {
    match sent {
        Sent::Words(words) => Given::Words(words.as_str().into()),
        Sent::Field(name) => Given::Words(match scope.record {
            Some(record) if name == "id" => record.id.as_str().into(),
            Some(record) => record.words(name),
            // Read with no record: its name stands for it.
            None => format!("{{{name}}}").into(),
        }),
        Sent::Lines(lines) => Given::Lines(lines.iter().map(|(name, sent)| (Words::from(name.as_str()), given(sent, scope))).collect()),
    }
}

/// Every call `placed` makes with `data` in it, by the id of the element
/// that makes it and which of its values or parts does: a component's once
/// for each record. The app's tests call each, as a press would.
pub(super) fn calls(placed: &[Placed], data: &Data) -> Vec<(String, Call)> {
    let mut found = Vec::new();
    collect(placed, Scope { data, ..Scope::bare() }, &mut found);
    found
}

fn collect(placed: &[Placed], scope: Scope, found: &mut Vec<(String, Call)>) {
    for one in placed {
        if let Some(shows) = &one.shows {
            for record in shown(shows, scope.data) {
                let at = format!("{}/{}", one.id, record.id);
                collect(&shows.layout, Scope { record: Some(record), values: &shows.values, at: &at, ..scope }, found);
            }
        }
        // One left out for a value the record lacks has nothing to press.
        let left_out = |(name, kind): (&str, &ValueKind)| !matches!(kind, ValueKind::List) && scope.record.is_some_and(|record| record.some(name).is_none());
        if one.shows.is_none() && own_value(one, scope).is_some_and(left_out) {
            continue;
        }
        let own = one.calls.iter().map(|(name, called)| (name, called));
        let parts = one.parts.iter().filter_map(|part| Some((&part.words, part.call.as_ref()?)));
        for (which, called) in own.chain(parts) {
            found.push((format!("{}, {which}", id(one, scope)), call(called, scope)));
        }
        let keeps = Made { placed: one, scope, item: None }.keeps();
        found.extend(keeps.map(|call| (format!("{}, its button", id(one, scope)), call)));
        collect(&one.elements, scope, found);
        for part in &one.parts {
            collect(&part.elements, scope, found);
        }
    }
}
