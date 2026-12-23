//! What the app shows, written in Markdown: objects (what is kept),
//! components (how a record looks) and pages (what goes where). `Ui` is all
//! of it: the files in `ui/`, which the build checks, then those saved while
//! the app runs, checked the same way. The app draws it; nothing here knows
//! how.
//!
//! A page is drawn at once, and filled again whenever what is kept changes
//! (`Source::fill`): the same elements, then one component per record.

// The checks the build runs (build.rs), which the app runs too: a file
// is read the same way whether it ships or is saved while the app runs.
// The build alone writes Rust, so that part goes unused here.
#[allow(dead_code)]
pub mod amend;
mod check;
mod fill;
pub mod keys;
#[allow(dead_code)]
pub(crate) mod outline;
// The build runs these; here they are only tested.
#[cfg(test)]
mod layout;
#[cfg(test)]
mod reference;
pub mod reply;

use std::sync::{Arc, LazyLock};

use serde_json::{Map, Value, json};

use crate::{Record, Region};
use fill::Made;

pub use check::{File, PINNED};

/// Words on the screen: written on a page, or a record's.
pub type Words = Arc<str>;

/// What the app can show: every object, component and page, those it ships,
/// then those saved while it runs.
#[derive(Clone, Debug)]
pub struct Ui {
    read: check::Ui,
    pages: Vec<Arc<Source>>,
    places: Vec<Arc<Place>>,
}

/// One page, as its file in `ui/pages/` lays it out.
#[derive(Debug)]
pub struct Source {
    /// Where its file is: `home`, the one the app opens on, or another;
    /// `settings/general` for one in a folder.
    pub name: Words,
    /// Its elements, checked: what `fill` makes them from.
    placed: Vec<check::Placed>,
    /// The routes it names in `## api`.
    routes: Vec<Route>,
}

/// A route a page names: a name of its own for one of the app's tools,
/// with some of what it is called with fixed. Called as `page/route`, the
/// rest given by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
    /// As the app calls it: `add_note` for `add-note`.
    pub name: Words,
    pub call: Call,
}

/// One value changed as soon as it is picked or typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// What keeps it.
    pub call: Call,
    /// What it is picked or typed in: an `Element::Select` or an
    /// `Element::Input`, with what is kept now in it.
    pub control: Arc<Node>,
}

/// A page with the records in it.
#[derive(Debug, PartialEq)]
pub struct Skeleton {
    pub name: Words,
    pub nodes: Vec<Node>,
}

/// One element on a page.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Unique across the pages.
    pub id: Words,
    pub region: Region,
    pub element: Element,
}

/// One part of an element that holds parts of its own (a tab, of tabs): its
/// words, and the elements inside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub words: Words,
    /// What picking it does.
    pub call: Option<Call>,
    pub holds: Arc<[Node]>,
}

/// One of the app's tools, and what to call it with. What a button does
/// when it is pressed.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub tool: Words,
    pub with: Arc<[(Words, Given)]>,
}

/// What a tool's argument is given.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Words(Words),
    /// What is typed in the input with this id.
    Typed(Words),
    /// Values of its own, by name.
    Lines(Arc<[(Words, Given)]>),
}

/// How big an element is. Every element that has sizes picks from these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

/// How the window's frame lays out one region, from `ui/layout.md`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// A row's height, or a column's width, in px; the content's is 0: it
    /// takes what the others leave.
    pub size: f32,
    /// How narrow and how wide the person may make it (px). A column that
    /// is not resizable has both at its size.
    pub min: f32,
    pub max: f32,
    /// Whether the person may drag its edge.
    pub resizable: bool,
    /// Whether it floats over the content, at its edge, instead of taking
    /// room beside it.
    pub overlay: bool,
    /// What of the app's own it shows before what a page puts there:
    /// `pages` (the list of pages), `running` (everything that runs),
    /// `themes` (a dropdown), `variations`.
    pub shows: &'static [&'static str],
}

/// The text of the file `folder`/`name` the app ships (`pages`, `home`).
pub fn shipped_text(folder: &str, name: &str) -> Option<&'static str> {
    UI_FILES.iter().find(|(known, file, _)| (*known, *file) == (folder, name)).map(|(_, _, text)| *text)
}

/// The frame every page sits in: one area per region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub header: Area,
    pub left: Area,
    pub content: Area,
    pub right: Area,
    pub footer: Area,
}

impl Layout {
    /// How `region` is laid out.
    pub fn area(&self, region: Region) -> Area {
        match region {
            Region::Header => self.header,
            Region::Left => self.left,
            Region::Content => self.content,
            Region::Right => self.right,
            Region::Footer => self.footer,
        }
    }

    /// Where the left and right columns go when the columns have `room` px
    /// across, with `gap` between them: each wants a width (`None`: it has
    /// nothing to show, or floats). The content must keep its `min`. When it
    /// cannot, the right column narrows towards its own `min`, then the left
    /// column does; when that is not enough, the right column folds into the
    /// content (after it), then the left column does (before it). No rule of
    /// its own: the frame's widths and mins decide, at every window size.
    pub fn fit(&self, room: f32, gap: f32, left: Option<f32>, right: Option<f32>) -> (Option<Fit>, Option<Fit>) {
        let mut widths = [left, right];
        let mins = [self.left.min.min(left.unwrap_or(0.)), self.right.min.min(right.unwrap_or(0.))];
        let needs = |widths: &[Option<f32>; 2]| self.content.min + widths.iter().flatten().map(|width| width + gap).sum::<f32>();
        // Folded, the right first, when even at their mins they do not fit.
        let mut folded = [false; 2];
        for side in [1, 0] {
            let at_mins = [0, 1].map(|other| widths[other].map(|_| mins[other]));
            if needs(&at_mins) > room && widths[side].take().is_some() {
                folded[side] = true;
            }
        }
        // The rest narrow from what they want, the right first.
        for side in [1, 0] {
            let over = needs(&widths) - room;
            if let Some(width) = widths[side].as_mut().filter(|_| over > 0.) {
                *width = (*width - over).max(mins[side]);
            }
        }
        let fit = |side: usize, wanted: Option<f32>| {
            wanted.map(|_| match widths[side] {
                Some(width) if !folded[side] => Fit::Beside(width),
                _ => Fit::Folded,
            })
        };
        (fit(0, left), fit(1, right))
    }
}

/// Where a column goes in the room the window gives (`Layout::fit`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// Beside the content, this wide (px).
    Beside(f32),
    /// Into the content column: the left's before its own, the right's after.
    Folded,
}

/// Where an object's records are: what each holds, and those that ship.
#[derive(Debug)]
pub struct Place {
    /// The object's name.
    pub name: String,
    /// What a record here holds: each value's name, and whether it must.
    pub values: Vec<(String, bool)>,
    /// The records that ship.
    shipped: Vec<Record>,
    /// Whether the app fills it while it runs (`## source`, `- app` in the
    /// object's file): no record is kept there, and none ships.
    pub live: bool,
    /// Whether it has one record, always there, with the object's name as
    /// its id (`- app: one`).
    pub one: bool,
}

/// A record compiled in: its id, and its values by name.
pub type ShippedRecord = (&'static str, &'static [(&'static str, &'static str)]);

/// What a shipped theme's folder carries besides its tokens: its frame,
/// its elements' looks, and records it shows while it is shown.
#[derive(Debug)]
pub struct ThemeParts {
    /// The theme's name, as the app knows the theme.
    pub theme: &'static str,
    /// Its frame (`layout.md`), whole; `None` keeps `LAYOUT`.
    pub layout: Option<Layout>,
    /// Each element, and the look it takes when a page names none.
    pub looks: &'static [(&'static str, &'static str)],
    /// Each measure it changes: the element, the measure's name, its px.
    pub measures: &'static [(&'static str, &'static str, f32)],
    /// Its keys (`keys.md`), as written; `None` when it carries none.
    pub keys: Option<&'static str>,
    /// Each place, and the records the theme shows there.
    pub records: &'static [(&'static str, &'static [ShippedRecord])],
}

impl ThemeParts {
    /// What the theme named `theme` carries; `None` for one that carries
    /// nothing besides tokens (the default, one made while the app runs).
    pub fn of(theme: &str) -> Option<&'static ThemeParts> {
        THEME_PARTS.iter().find(|parts| parts.theme == theme)
    }

    /// The frame the theme named `theme` lays pages in.
    pub fn layout(theme: &str) -> &'static Layout {
        Self::of(theme).and_then(|parts| parts.layout.as_ref()).unwrap_or(&LAYOUT)
    }

    /// The look `element` takes in the theme named `theme` when a page
    /// names none; `None` when the theme does not say.
    pub fn look(theme: &str, element: &str) -> Option<&'static str> {
        Self::of(theme)?.looks.iter().find(|(named, _)| *named == element).map(|(_, look)| *look)
    }
}

/// A width or a height an element folds or grows by, from `## measures` in
/// its file (`measure::GRID_TILE`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    element: &'static str,
    name: &'static str,
    px: f32,
}

impl Measure {
    /// Its px in the theme named `theme`: the theme's own, or the element's.
    pub fn px(self, theme: &str) -> f32 {
        let own = ThemeParts::of(theme).and_then(|parts| parts.measures.iter().find(|(element, name, _)| (*element, *name) == (self.element, self.name)));
        own.map_or(self.px, |(_, _, px)| *px)
    }
}

/// One language of the app's own words (`ui/words/en.md`).
#[derive(Debug, PartialEq)]
pub struct Language {
    /// `en`.
    pub code: &'static str,
    /// What its speakers call it: `English`.
    pub name: &'static str,
    words: &'static [&'static str],
}

impl Language {
    /// The language by its code or its own name, case aside.
    pub fn named(name: &str) -> Option<&'static Language> {
        let same = |known: &str| known.to_lowercase() == name.trim().to_lowercase();
        LANGUAGES.iter().find(|language| same(language.code) || same(language.name))
    }

    pub fn say(&self, word: Word) -> &'static str {
        self.words[word.0]
    }

    /// The word with its `{places}` filled in: each one's name, and what goes there.
    pub fn fill(&self, word: Word, with: &[(&str, &str)]) -> String {
        with.iter().fold(self.say(word).to_string(), |words, (name, value)| words.replace(&format!("{{{name}}}"), value))
    }
}

/// One of the app's own words, whatever the language (`word::CHAT_SEND`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Word(usize);

/// The keys the app ships, as `ui/keys.md` binds them, in order.
pub fn shipped_keys() -> Vec<keys::Binding> {
    keys::read("ui/keys.md", KEYS).expect("the build checks ui/keys.md")
}

/// The keys the theme named `theme` carries, read over the app's own;
/// none for a theme that carries none.
pub fn theme_keys(theme: &str) -> Vec<keys::Binding> {
    let text = ThemeParts::of(theme).and_then(|parts| parts.keys);
    text.map(|text| keys::read("keys.md", text).expect("the build checks a shipped theme's keys.md")).unwrap_or_default()
}

impl keys::Does {
    /// What a chord does, as the call a press makes: the tool and each
    /// name as the app calls them (`set_preferences` for `set-preferences`).
    pub fn call(&self) -> Call {
        let with = self.with.iter().map(|(name, words)| (Words::from(keys::as_called(name)), Given::Words(words.as_str().into()))).collect();
        Call { tool: keys::as_called(&self.tool).into(), with }
    }
}

/// Every record the pages show, by the object it is of.
#[derive(Debug, Default)]
pub struct Data(Vec<(Words, Vec<Record>)>);

/// Every page, component and object `ui/` ships.
static SHIPPED: LazyLock<Ui> = LazyLock::new(|| Ui::of(fill::SHIPPED.clone()));

impl Ui {
    /// What ships.
    pub fn shipped() -> &'static Ui {
        &SHIPPED
    }

    /// What ships, and `saved` beside it, each read and checked as a shipped
    /// file is. One with a mistake is left out, and each mistake is said.
    pub fn with(saved: &[File]) -> (Ui, Vec<String>) {
        let mut read = fill::SHIPPED.clone();
        let problems = read.add("", saved);
        (Ui::of(read), problems)
    }

    fn of(read: check::Ui) -> Ui {
        let page = |page: &check::Page| Arc::new(Source { name: page.name.as_str().into(), placed: page.placed.clone(), routes: fill::routes(&page.routes) });
        let place = |object: &check::Object| {
            let shipped = read.records.iter().find(|(name, _)| *name == object.name).map(|(_, records)| records.as_slice()).unwrap_or_default();
            Arc::new(Place {
                name: object.name.clone(),
                values: object.values.iter().map(|value| (value.name.clone(), value.kind.needed())).collect(),
                shipped: shipped.iter().map(|(id, values)| Record { id: id.clone(), values: values.clone() }).collect(),
                live: object.live,
                one: object.one,
            })
        };
        Ui { pages: read.pages.iter().map(page).collect(), places: read.objects.iter().map(place).collect(), read }
    }

    /// Every page, those that ship first.
    pub fn pages(&self) -> &[Arc<Source>] {
        &self.pages
    }

    /// The page named `name`, or why there is none.
    pub fn page(&self, name: &str) -> Result<&Arc<Source>, String> {
        self.pages.iter().find(|page| &*page.name == name).ok_or_else(|| {
            let names: Vec<&str> = self.pages.iter().map(|page| &*page.name).collect();
            format!("{name}: not a page this app has ({})", names.join(", "))
        })
    }

    /// The way to the page named `name`: every page above it, the top one
    /// first, then itself. How deep it is, is how many there are.
    pub fn way(&self, name: &str) -> Vec<&Arc<Source>> {
        let steps = name.match_indices('/').map(|(at, _)| &name[..at]).chain([name]);
        steps.filter_map(|step| self.page(step).ok()).collect()
    }

    /// Where each object's records are.
    pub fn places(&self) -> &[Arc<Place>] {
        &self.places
    }

    /// Where the records of the object named `name` are, or why nowhere.
    pub fn place(&self, name: &str) -> Result<&Arc<Place>, String> {
        self.places.iter().find(|place| place.name == name).ok_or_else(|| {
            let names: Vec<&str> = self.places.iter().map(|place| place.name.as_str()).collect();
            format!("{name}: not an object this app has ({})", names.join(", "))
        })
    }

    /// Every call the pages and the components make, by the file that makes
    /// it (`pages/home.md`), as a press would.
    pub fn calls(&self) -> Vec<(String, Call)> {
        let pages = self.read.pages.iter().map(|page| (format!("pages/{}.md", page.name), &page.placed));
        let components = self.read.components.iter().map(|component| (format!("components/{}.md", component.name), &component.layout));
        pages.chain(components).flat_map(|(file, placed)| fill::own_calls(placed).into_iter().map(move |call| (file.clone(), call))).collect()
    }

    /// Every call the pages make with `data` in them, by what makes it;
    /// then those of the lists the frame shows on every page.
    pub fn presses(&self, data: &Data) -> Vec<(String, Call)> {
        let pages = self.pages.iter().flat_map(|page| fill::calls(&page.placed, data));
        let frame = check::FRAME_LISTS.iter().filter_map(|(shows, _, _)| check::frame_list(shows, &self.read).ok()).flat_map(|placed| fill::calls(&placed, data));
        // And those of the lists a pane of the workspace shows.
        let panes = check::PANE_LISTS.iter().filter_map(|(component, object)| check::listed("panes", component, object, &self.read).ok()).flat_map(|placed| fill::calls(&placed, data));
        pages.chain(frame).chain(panes).collect()
    }

    /// The component `component` once for each record `data` holds of
    /// `object`, as a page's `- component: object` would make them, with
    /// ids that start with `under`. For what the app draws itself and is
    /// no page: a pane of the workspace asks here for its tabs and for
    /// what a tab shows (`check::PANE_LISTS`). Nothing when the component
    /// and the object do not fit, which the build refuses for those lists.
    pub fn listed(&self, under: &str, component: &str, object: &str, data: &Data) -> Vec<Node> {
        check::listed(under, component, object, &self.read).map(|placed| fill::page(&placed, data)).unwrap_or_default()
    }

    /// What the frame's list `shows` holds, with `data` in it: its
    /// component, once for each record of its object (`check::FRAME_LISTS`),
    /// as a page's `- running-line: running` would make them. The frame is
    /// drawn by the app and is no page, so it asks here for what Markdown
    /// lays out. Nothing for a name that is no such list.
    pub fn frame_list(&self, shows: &str, data: &Data) -> Vec<Node> {
        check::frame_list(shows, &self.read).map(|placed| fill::page(&placed, data)).unwrap_or_default()
    }

    /// What the file `folder`/`name` shows or holds, one line each.
    fn lines(&self, folder: &str, name: &str) -> Vec<String> {
        match folder {
            "pages" => self.page(name).map(|page| [fill::lines(&page.placed), fill::route_lines(&page.routes)].concat()).unwrap_or_default(),
            "components" => self.read.components.iter().find(|component| component.name == name).map(|component| fill::lines(&component.layout)).unwrap_or_default(),
            _ => {
                let values = self.read.objects.iter().filter(|object| object.name == name).flat_map(|object| &object.values);
                values.map(|value| format!("data: {}: {}", value.name, value.kind.written())).collect()
            }
        }
    }

    /// What changing the file `folder`/`name` from what it says here into
    /// what it says in `now` changes: each line taken away (`- `), then each
    /// added (`+ `). Empty when it shows the same.
    pub fn changes(&self, now: &Ui, folder: &str, name: &str) -> Vec<String> {
        let (mut before, mut after) = (self.lines(folder, name), now.lines(folder, name));
        // The same line on both sides is no change; each pairs once.
        before.retain(|line| match after.iter().position(|other| other == line) {
            Some(at) => {
                after.remove(at);
                false
            }
            None => true,
        });
        before.into_iter().map(|line| format!("- {line}")).chain(after.into_iter().map(|line| format!("+ {line}"))).collect()
    }

    /// Everything a page can be written with, for whoever writes one: each
    /// element, component and object, what it is, and what it takes.
    pub fn describe(&self) -> Value {
        let holds = |one: &check::Contract| match &one.holds {
            check::Holds::Nothing => Value::Null,
            check::Holds::Elements => "elements".into(),
            check::Holds::Parts { part, .. } => part.as_str().into(),
        };
        let element = |one: &check::Contract| {
            let data: Map<String, Value> = one.data.iter().map(|datum| (datum.name.clone(), datum.kind.written().into())).collect();
            json!({ "about": one.about, "data": data, "looks": one.looks, "sizes": one.sizes, "measures": one.measures.iter().map(|(name, px)| (name.clone(), (*px).into())).collect::<Map<String, Value>>(), "holds": holds(one) })
        };
        let elements: Map<String, Value> = self.read.contracts.iter().map(|one| (one.name.clone(), element(one))).collect();
        let components: Map<String, Value> = self.read.components.iter().map(|one| (one.name.clone(), one.about.as_str().into())).collect();
        let data = |object: &check::Object| object.values.iter().map(|value| (value.name.clone(), value.kind.written().into())).collect::<Map<String, Value>>();
        let objects: Map<String, Value> = self.read.objects.iter().map(|one| (one.name.clone(), json!({ "about": one.about, "data": data(one) }))).collect();
        json!({ "elements": elements, "components": components, "objects": objects })
    }
}

impl Source {
    /// Its own name, as a person reads it: `Workspace folder`.
    pub fn title(&self) -> String {
        check::titled(check::last(&self.name))
    }

    /// The routes it names in `## api`, in order.
    pub fn routes(&self) -> &[Route] {
        &self.routes
    }

    /// The page, with `data` in it.
    pub fn fill(&self, data: &Data) -> Skeleton {
        Skeleton { name: self.name.clone(), nodes: fill::page(&self.placed, data) }
    }
}

impl Skeleton {
    /// Its elements in `region`, in order.
    pub fn in_region(&self, region: Region) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(move |node| node.region == region)
    }
}

impl Place {
    /// Whether a record with this id ships here.
    pub fn ships(&self, id: &str) -> bool {
        self.shipped.iter().any(|record| record.id == id)
    }

    /// Whether a record here may hold `values`, or why not.
    pub fn check(&self, values: &[(String, String)]) -> Result<(), String> {
        if let Some((name, _)) = values.iter().find(|(name, _)| !self.values.iter().any(|(known, _)| known == name)) {
            let names: Vec<&str> = self.values.iter().map(|(name, _)| name.as_str()).collect();
            return Err(format!("{}: no `{name}` there ({})", self.name, names.join(", ")));
        }
        let given = |needed: &str| values.iter().any(|(name, words)| name == needed && !words.trim().is_empty());
        match self.values.iter().find(|(name, needed)| *needed && !given(name)) {
            Some((name, _)) => Err(format!("{}: the {name} is missing", self.name)),
            None => Ok(()),
        }
    }
}

impl Data {
    /// What each object of `ui` has: the records that ship, then those
    /// `kept` for it; one kept under a shipped one's id is shown instead of
    /// it. One the app fills is left empty, for `fill_live`.
    pub fn new(ui: &Ui, mut kept: impl FnMut(&Place) -> Vec<Record>) -> Data {
        let records = |place: &Arc<Place>| {
            let mut all = crate::Records { records: place.shipped.clone(), ..Default::default() };
            if !place.live {
                kept(place).into_iter().for_each(|record| _ = all.keep(record));
            }
            // A shipped one that was removed is kept as one that says nothing.
            all.records.retain(|record| !record.values.is_empty());
            (Words::from(place.name.as_str()), all.records)
        };
        Data(ui.places.iter().map(records).collect())
    }

    /// Put in what each live object of `ui` holds now, as `live` says from
    /// the rest: the app's own values, read while it runs.
    pub fn fill_live(&mut self, ui: &Ui, mut live: impl FnMut(&Place, &Data) -> Vec<Record>) {
        for place in ui.places.iter().filter(|place| place.live) {
            let records = live(place, self);
            if let Some((_, held)) = self.0.iter_mut().find(|(name, _)| **name == *place.name) {
                *held = records;
            }
        }
    }

    /// Put these records in the place of those `object` has, as when the app
    /// shows one of its own change before everything is read again.
    pub fn replace(&mut self, object: &str, records: Vec<Record>) {
        if let Some((_, held)) = self.0.iter_mut().find(|(name, _)| **name == *object) {
            *held = records;
        }
    }

    /// Show, after each place's own, the records the theme named `theme`
    /// ships there: shown while it is, never kept. One whose id the place
    /// holds already is left out: the place's own comes first.
    pub fn add_theme(&mut self, theme: &str) {
        let Some(parts) = ThemeParts::of(theme) else { return };
        for (place, records) in parts.records {
            let Some((_, held)) = self.0.iter_mut().find(|(name, _)| **name == **place) else { continue };
            for (id, values) in records.iter() {
                if held.iter().any(|record| record.id == *id) {
                    continue;
                }
                held.push(Record { id: id.to_string(), values: values.iter().map(|(name, words)| (name.to_string(), words.to_string())).collect() });
            }
        }
    }

    /// The records of an object.
    pub fn records(&self, object: &str) -> &[Record] {
        self.0.iter().find(|(name, _)| **name == *object).map_or(&[], |(_, records)| records)
    }
}

// How a component reads a record: what the build writes calls these.
impl Record {
    /// Its words under `name`; none when it has none, or they are blank.
    pub fn some(&self, name: &str) -> Option<Words> {
        self.values.iter().find(|(key, words)| key == name && !words.trim().is_empty()).map(|(_, words)| words.as_str().into())
    }

    /// Its words under `name`, empty when it has none.
    pub fn words(&self, name: &str) -> Words {
        self.some(name).unwrap_or_default()
    }

    /// Its words under `name` as a list: `rust, gpui` is two.
    pub fn list(&self, name: &str) -> Vec<Words> {
        self.words(name).split(',').map(str::trim).filter(|word| !word.is_empty()).map(Words::from).collect()
    }
}

// Element, each element's looks, `element` and the files of ui/
// (UI_FILES): written by build.rs from ui/.
include!(concat!(env!("OUT_DIR"), "/ui.rs"));

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place { name: "projects".to_string(), values: vec![("title".to_string(), true), ("tags".to_string(), false)], shipped: Vec::new(), live: false, one: false }
    }

    fn values(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|&(name, words)| (name.to_string(), words.to_string())).collect()
    }

    #[test]
    fn a_place_takes_only_what_its_component_shows() {
        assert_eq!(place().check(&values(&[("title", "A")])), Ok(()));
        assert_eq!(place().check(&values(&[("title", " ")])), Err("projects: the title is missing".to_string()));
        assert_eq!(place().check(&values(&[("title", "A"), ("color", "red")])), Err("projects: no `color` there (title, tags)".to_string()));
    }

    #[test]
    fn a_record_gives_a_component_its_words() {
        let record = Record { id: "a".to_string(), values: values(&[("title", "A"), ("tags", "rust, , gpui"), ("about", "")]) };
        assert_eq!(&*record.words("title"), "A");
        assert_eq!(record.some("about"), None);
        assert_eq!(record.list("tags").iter().map(|word| &**word).collect::<Vec<_>>(), ["rust", "gpui"]);
        assert!(record.list("none").is_empty());
    }

    /// Two records for every object, the lists with two words each.
    fn two() -> Data {
        let full = |place: &Place, id: &str| Record { id: id.to_string(), values: place.values.iter().map(|(name, _)| (name.clone(), "a, b".to_string())).collect() };
        let both = |place: &Place| vec![full(place, "one"), full(place, "two")];
        let mut data = Data::new(Ui::shipped(), both);
        data.fill_live(Ui::shipped(), |place, _| both(place));
        data
    }

    /// Every page builds, and no two of its elements share an id: what is
    /// remembered is kept by it.
    #[test]
    fn every_page_fills_and_every_id_is_its_own() {
        for data in [Data::default(), two()] {
            for page in Ui::shipped().pages() {
                let skeleton = page.fill(&data);
                let ids: std::collections::HashSet<&str> = skeleton.nodes.iter().map(|node| &*node.id).collect();
                assert_eq!(ids.len(), skeleton.nodes.len(), "{}", page.name);
            }
        }
    }

    fn file(folder: &str, name: &str, text: &str) -> File {
        File { folder: folder.to_string(), name: name.to_string(), text: text.to_string() }
    }

    /// The elements on the page `name`, which `files` add, with `data`.
    fn drawn(files: &[File], name: &str, data: impl FnOnce(&Ui) -> Data) -> Vec<Node> {
        let (ui, problems) = Ui::with(files);
        assert!(problems.is_empty(), "{problems:?}");
        ui.page(name).unwrap().fill(&data(&ui)).nodes
    }

    /// An object, a component that shows it and a page, all added while the
    /// app runs: the page is drawn as a shipped one is.
    #[test]
    fn an_object_a_component_and_a_page_are_added_while_it_runs() {
        let files = [
            file("objects", "notes", "Notes.\n## data\n- title: text\n- tags: list\n"),
            file("components", "note-card", "One note.\n## layout\n- card: {title}\n  - tag: {tags}\n  - form\n"),
            file("pages", "notes", "## content\n- note-card: notes\n  - empty: No notes yet\n- form: notes\n"),
        ];
        let note = Record { id: "one".to_string(), values: values(&[("title", "Buy milk"), ("tags", "home, food")]) };
        let nodes = drawn(&files, "notes", |ui| Data::new(ui, |place| if place.name == "notes" { vec![note.clone()] } else { Vec::new() }));
        let Element::Card { title, holds, .. } = &nodes[0].element else { panic!("{nodes:?}") };
        assert_eq!(title.as_deref(), Some("Buy milk"));
        assert!(nodes[0].id.starts_with("notes/content/1/one/"), "{}", nodes[0].id);
        // Two tags, then the form that changes it.
        assert!(matches!(&holds[1].element, Element::Tag { text, .. } if &**text == "food"));
        let Element::Form { object: Some(call), holds: fields, .. } = &holds[2].element else { panic!("{holds:?}") };
        assert!(matches!(&fields[0].holds[0].element, Element::Input { value: Some(now), .. } if &**now == "Buy milk"));
        assert_eq!(call.with[1], ("id".into(), Given::Words("one".into())));
        // The page's own form adds one: it names no record, and its boxes are empty.
        let Element::Form { object: Some(call), holds: fields, .. } = &nodes[1].element else { panic!("{nodes:?}") };
        assert_eq!(call.with.iter().map(|(name, _)| &**name).collect::<Vec<_>>(), ["place", "values"]);
        assert!(matches!(&fields[0].holds[0].element, Element::Input { value: None, .. }));

        let empty = drawn(&files, "notes", |_| Data::default());
        assert!(matches!(&empty[0].element, Element::Empty { title, .. } if &**title == "No notes yet"), "{empty:?}");

        // What ships keeps its name, and a page names only what there is.
        let wrong = |folder: &str, name: &str, text: &str| Ui::with(&[file(folder, name, text)]).1;
        assert_eq!(wrong("pages", "server", "## content\n- label: A\n"), ["pages/server.md: `server` is a page the app ships: another name"]);
        assert!(wrong("pages", "y", "## content\n- project-card: themes\n")[0].contains("project-card cannot show themes"));
    }

    /// The pinned pages are pages the app ships. A file saved under one's
    /// name is the person's own content for it: read well, it is shown in
    /// the shipped one's place, and the pages are as many, in the same
    /// order; with a mistake it is left out and said, and the shipped one
    /// still shows. Any other shipped page's name stays taken.
    #[test]
    fn a_saved_pinned_page_is_shown_in_the_shipped_ones_place_and_a_broken_one_is_not() {
        let names = |ui: &Ui| ui.pages().iter().map(|page| page.name.to_string()).collect::<Vec<String>>();
        let shipped = names(Ui::shipped());
        assert_eq!(PINNED, ["dashboard", "home", "settings"]);
        for pinned in PINNED {
            assert!(shipped.contains(&pinned.to_string()), "{pinned}: {shipped:?}");
            let (ui, problems) = Ui::with(&[file("pages", pinned, "## content\n- label: Mine\n")]);
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(names(&ui), shipped, "{pinned}");
            let nodes = ui.page(pinned).unwrap().fill(&Data::default()).nodes;
            assert!(matches!(&nodes[..], [Node { element: Element::Label { text, .. }, .. }] if &**text == "Mine"), "{nodes:?}");

            let (ui, problems) = Ui::with(&[file("pages", pinned, "## content\n- nothing-like-it: A\n")]);
            assert!(problems.len() == 1 && problems[0].starts_with(&format!("pages/{pinned}.md, line 2: `nothing-like-it`: not an element")), "{problems:?}");
            assert_eq!(names(&ui), shipped);
            assert_eq!(ui.page(pinned).unwrap().fill(&Data::default()), Ui::shipped().page(pinned).unwrap().fill(&Data::default()), "{pinned}: the shipped one still shows");
        }
        // The files in `ui/` themselves are read once: a second one by a
        // pinned page's name there is taken, as any name is.
        let mut read = fill::SHIPPED.clone();
        assert_eq!(read.add("ui/", &[file("pages", "home", "## content\n- label: A\n")]), ["ui/pages/home.md: `home` is a page the app ships: another name"]);
    }

    /// `{id}` in a component is the id of the record it shows, as words:
    /// what an element that is found by an id (a terminal) is given.
    #[test]
    fn a_component_shows_the_id_of_its_record() {
        let files = [
            file("objects", "notes", "Notes.\n## data\n- title: text\n"),
            file("components", "note-line", "One note.\n## layout\n- label: {title}\n  - about: {id}\n- terminal: {id}\n"),
            file("pages", "notes", "## content\n- note-line: notes\n  - empty: No notes yet\n"),
        ];
        let note = |id: &str| Record { id: id.to_string(), values: values(&[("title", "Buy milk")]) };
        let nodes = drawn(&files, "notes", |ui| Data::new(ui, |place| if place.name == "notes" { vec![note("one"), note("two")] } else { Vec::new() }));
        assert!(matches!(&nodes[0].element, Element::Label { about: Some(about), .. } if &**about == "one"), "{nodes:?}");
        assert!(matches!(&nodes[1].element, Element::Terminal { id, .. } if &**id == "one"), "{nodes:?}");
        assert!(matches!(&nodes[3].element, Element::Terminal { id, .. } if &**id == "two"), "{nodes:?}");
    }

    /// The open session's terminal takes the height its column has left;
    /// a page that names no look has the fixed one, as the gallery's first.
    #[test]
    fn the_open_sessions_terminal_fills_and_one_with_no_look_is_fixed() {
        let looks = |page: &str| {
            let nodes = Ui::shipped().page(page).unwrap().fill(&two()).nodes;
            fn found(nodes: &[Node], looks: &mut Vec<TerminalLook>) {
                for node in nodes {
                    match &node.element {
                        Element::Terminal { look, .. } => looks.push(*look),
                        Element::Card { holds, .. } => found(holds, looks),
                        _ => {}
                    }
                }
            }
            let mut looks = Vec::new();
            found(&nodes, &mut looks);
            looks
        };
        // One for each of the two records the test fills `session` with.
        assert_eq!(looks("server"), [TerminalLook::Fill, TerminalLook::Fill]);
        assert_eq!(looks("gallery"), [TerminalLook::Fixed, TerminalLook::Fill]);
        assert_eq!(TerminalLook::THEMES, TerminalLook::Fixed);
    }

    /// Words in a component may have a record's values inside them, and a
    /// name the object does not have is refused there as it is alone.
    #[test]
    fn words_in_a_component_take_a_records_values_inside_them() {
        let object = file("objects", "notes", "Notes.\n## data\n- title: text\n- by: text, optional\n");
        let page = file("pages", "notes", "## content\n- note-line: notes\n  - empty: No notes yet\n- label: On a page {title} is only letters\n");
        let files = [object.clone(), file("components", "note-line", "One note.\n## layout\n- card: Note {title}\n  - label: {title} ({id}){by}, an open { brace\n"), page.clone()];
        let note = Record { id: "one".to_string(), values: values(&[("title", "Buy milk")]) };
        let nodes = drawn(&files, "notes", |ui| Data::new(ui, |place| if place.name == "notes" { vec![note.clone()] } else { Vec::new() }));
        let Element::Card { title, holds, .. } = &nodes[0].element else { panic!("{nodes:?}") };
        assert_eq!(title.as_deref(), Some("Note Buy milk"));
        assert!(matches!(&holds[0].element, Element::Label { text, .. } if &**text == "Buy milk (one), an open { brace"), "{holds:?}");
        assert!(matches!(&nodes[1].element, Element::Label { text, .. } if &**text == "On a page {title} is only letters"), "{nodes:?}");

        let wrong = Ui::with(&[object, file("components", "note-line", "One note.\n## layout\n- card: Note {nothing}\n"), page]).1;
        assert!(wrong.iter().any(|problem| problem.contains("{nothing}: notes has only")), "{wrong:?}");
    }

    /// A form sends what is typed, and what it does not ask for as it was.
    #[test]
    fn a_form_keeps_the_rest_of_the_record() {
        let files = [file("components", "rename", "Its name.\n## layout\n- form\n  - field: Title\n"), file("pages", "names", "## content\n- rename: projects\n- form: preferences\n  - field: Theme\n")];
        let nodes = drawn(&files, "names", |ui| {
            let mut data = Data::new(ui, |_| vec![Record { id: "a".to_string(), values: values(&[("title", "A"), ("uses", "rust")]) }]);
            data.0.iter_mut().for_each(|(name, records)| match &**name {
                "projects" => records.retain(|record| record.id == "a"),
                "themes" => *records = ["Default", "Cat"].map(|name| Record { id: name.to_string(), values: values(&[("name", name)]) }).to_vec(),
                "preferences" => *records = vec![Record { id: "preferences".to_string(), values: values(&[("theme", "Cat"), ("font", "Amarante")]) }],
                _ => {}
            });
            data
        });
        let typed = |id: &str| Given::Typed(id.into());
        let Element::Form { object: Some(call), .. } = &nodes[0].element else { panic!("{nodes:?}") };
        let expected: Arc<[(Words, Given)]> = Arc::from([("title".into(), typed("names/content/1/a/1/title")), ("uses".into(), Given::Words("rust".into()))]);
        assert_eq!(call.with[2], ("values".into(), Given::Lines(expected)));
        // The app's own: the one record there is, and only what is asked for.
        let Element::Form { object: Some(call), holds, .. } = &nodes[1].element else { panic!("{nodes:?}") };
        assert_eq!(call.with[1], ("id".into(), Given::Words("preferences".into())));
        assert_eq!(call.with[2], ("values".into(), Given::Lines(Arc::from([("theme".into(), typed("names/content/2/theme"))]))));
        let Element::Select { value, holds: options, .. } = &holds[0].holds[0].element else { panic!("{holds:?}") };
        assert_eq!((value.as_deref(), options.iter().map(|option| &*option.words).collect::<Vec<_>>()), (Some("Cat"), vec!["Default", "Cat"]));
    }

    #[test]
    fn a_change_says_what_it_takes_away_and_adds() {
        let changes = |folder: &str, was: &str, now: &str| {
            let [was, now] = [was, now].map(|text| {
                let (ui, problems) = Ui::with(&[file(folder, "change-a", text)]);
                assert!(problems.is_empty(), "{problems:?}");
                ui
            });
            was.changes(&now, folder, "change-a")
        };
        let page = "## content\n- label: Notes\n- button: Add\n";
        assert_eq!(
            changes("pages", page, "## content\n- label: Notes\n- button.quiet: Clear\n\n## right\n- app-card: app\n"),
            ["- content: button: Add", "+ content: button.quiet: Clear", "+ right: app-card: app"]
        );
        assert!(changes("pages", page, page).is_empty());
        assert_eq!(changes("pages", "## api\n- add-note: save-data\n  - place: projects\n", page), ["- api: add_note: save_data (place: projects)", "+ content: label: Notes", "+ content: button: Add"]);
        assert_eq!(changes("components", "A.\n## layout\n- label: {a}\n", "A.\n## layout\n- label: {b}\n"), ["- layout: label: {a}", "+ layout: label: {b}"]);
        assert_eq!(changes("objects", "A.\n## data\n- a: text\n", "A.\n## data\n- a: list\n"), ["- data: a: text", "+ data: a: list"]);
    }

    /// Whoever writes a page is told all it can be written with.
    #[test]
    fn it_describes_what_a_page_is_written_with() {
        let described = Ui::shipped().describe();
        assert_eq!(described["elements"]["button"]["data"], json!({ "label": "text", "call": "tool", "say": "text, optional" }));
        assert_eq!(described["objects"]["projects"]["data"], json!({ "title": "text", "about": "text, optional", "uses": "list" }));
        assert!(described["components"]["project-card"].as_str().unwrap().starts_with("One project"));
    }

    /// The frame narrows, then folds, as the window does: the right first.
    #[test]
    fn columns_narrow_then_fold_as_the_room_shrinks() {
        let area = |size: f32, min: f32| Area { size, min, max: size.max(min), resizable: min != size, overlay: false, shows: &[] };
        let layout = Layout { header: area(44., 44.), left: area(240., 160.), content: area(0., 320.), right: area(280., 200.), footer: area(44., 44.) };
        let fit = |room: f32| layout.fit(room, 12., Some(240.), Some(280.));
        // Room for all: as wanted. 320 + 252 + 292.
        assert_eq!(fit(864.), (Some(Fit::Beside(240.)), Some(Fit::Beside(280.))));
        // 64 short: the right gives it.
        assert_eq!(fit(800.), (Some(Fit::Beside(240.)), Some(Fit::Beside(216.))));
        // 104 short: the right to its min, then the left.
        assert_eq!(fit(760.), (Some(Fit::Beside(216.)), Some(Fit::Beside(200.))));
        // Both at their mins and still short: the right folds; the left takes its width back.
        assert_eq!(fit(600.), (Some(Fit::Beside(240.)), Some(Fit::Folded)));
        // Not even the left at its min: both fold.
        assert_eq!(fit(400.), (Some(Fit::Folded), Some(Fit::Folded)));
        // A column with nothing to show takes no room, and is not folded.
        assert_eq!(layout.fit(600., 12., None, Some(280.)), (None, Some(Fit::Beside(268.))));
    }

    /// The shipped themes' parts are found by the theme's name; one that
    /// carries none keeps the app's frame and looks.
    #[test]
    fn a_theme_carries_its_frame_looks_and_records() {
        assert_eq!(ThemeParts::look("Corporate", "card"), Some("outlined"));
        assert_eq!(ThemeParts::look("Corporate", "button"), None);
        assert_eq!(ThemeParts::look("Nowhere", "card"), None);
        assert!(!ThemeParts::layout("Corporate").left.resizable);
        assert_eq!(ThemeParts::layout("Nowhere"), &LAYOUT);
        assert_eq!(CardLook::named("outlined"), Some(CardLook::Outlined));
        assert_eq!(CardLook::THEMES, CardLook::Glass);
    }

    /// A theme's records follow the place's own, and never replace one.
    #[test]
    fn a_themes_records_follow_the_places_own() {
        let kept = |id: &str| Record { id: id.to_string(), values: vec![("title".to_string(), id.to_string())] };
        let mut data = Data(vec![("projects".into(), vec![kept("dry"), kept("nebula")])]);
        data.add_theme("Cosmic");
        // Cosmic's nebula is not shown over the place's own nebula.
        assert_eq!(data.records("projects"), [kept("dry"), kept("nebula")]);
        let mut data = Data(vec![("projects".into(), vec![kept("dry")])]);
        data.add_theme("Cosmic");
        assert_eq!(data.records("projects").iter().map(|record| record.id.as_str()).collect::<Vec<_>>(), ["dry", "nebula"]);
        data.add_theme("Nowhere");
        assert_eq!(data.records("projects").len(), 2);
    }

    /// The frame's list of what runs: the shipped component, once for each
    /// record, with the record's words and its id in the call a press makes.
    #[test]
    fn the_frame_lists_what_runs_a_line_each_from_its_component() {
        let ui = Ui::shipped();
        let record = |id: &str, name: &str, state: &str, open: &str| Record {
            id: id.to_string(),
            values: values(&[("name", name), ("what", "helper"), ("where", "On this computer"), ("state", state), ("doing", "Asking the model"), ("open", open)]),
        };
        let mut data = Data::new(ui, |_| Vec::new());
        assert!(ui.frame_list("running", &data).is_empty(), "nothing runs: no line");
        data.replace("running", vec![record("helper-1", "helper 1", "working", "yes"), record("shell-2", "shell 2", "needs-you", "")]);
        let lines = ui.frame_list("running", &data);
        let said: Vec<(&str, &str, &str, &str, bool)> = lines
            .iter()
            .map(|node| match &node.element {
                Element::StatusLine { name, about, state, open, .. } => (&*node.id, &**name, about.as_deref().unwrap_or_default(), &**state, open.is_some()),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            said,
            [("frame/running/1/helper-1/1", "helper 1", "Asking the model", "working", true), ("frame/running/1/shell-2/1", "shell 2", "Asking the model", "needs-you", false)]
        );
        let Element::StatusLine { call: Some(call), .. } = &lines[1].element else { panic!("{lines:?}") };
        assert_eq!((&*call.tool, &*call.with), ("open_running", &[("id".into(), Given::Words("shell-2".into()))][..]));
        // A press on each is among the calls the app's tests make.
        let presses = ui.presses(&data);
        assert_eq!(presses.iter().filter(|(_, call)| &*call.tool == "open_running").count(), 2, "{presses:?}");
        assert!(ui.frame_list("pages", &data).is_empty());
    }

    /// The way to a page is read from its name, at any depth, and each step
    /// is a page that can be opened.
    #[test]
    fn the_way_to_a_page_is_where_its_file_is() {
        let way = |name: &str| Ui::shipped().way(name).iter().map(|page| page.title()).collect::<Vec<_>>();
        assert_eq!(way("home"), ["Home"]);
        assert_eq!(way("settings/state"), ["Settings", "State"]);
    }
}
