//! What the pages are shown of the workspace: the layout turned into the
//! records the app's own objects hold, and, for each tab a pane shows,
//! the records of its thing. Words only; nothing here draws.
//!
//! | object       | records                                   | from    |
//! |--------------|-------------------------------------------|---------|
//! | `pane-tabs`  | one for each tab of each pane             | `tabs`  |
//! | `panes`      | one for each pane                         | `panes` |
//! | `pane-empty` | what an empty pane says: there is one     | `empty` |
//!
//! What a tab shows is drawn from the components its thing's own page
//! uses (`ui/components/turn-line.md`, `instance-panel.md`,
//! `artifact-card.md`), each filled with that thing's records. Those
//! objects (`turns`, `instance`, `question`, `artifacts`) hold only the
//! open instance's on a page; a pane shows any instance, so its records
//! are made here, for each instance and artifact a pane shows now
//! (`read`), by the same functions that fill the instance page.

use dry_core::Record;
use dry_core::engine::Seen;
use dry_core::instances::{Shown as Instance, Summary};
use dry_core::ui::{Language, Ui, word};
use dry_core::ui::keys::InForce;

use super::{Kind, Layout, Thing, act};
use crate::instances::{Whole, pictures};
use crate::instances::shown::{self as instances, On};
use crate::instances::steered::Steered;
use crate::store::Store;

/// How a thing with no state of its own is said to stand, where a mark
/// must be drawn: at rest.
const AT_REST: &str = "waiting";

/// A record with these values; a blank one is left out, as a value not given.
fn record(id: &str, values: &[(&str, &str)]) -> Record {
    let kept = values.iter().filter(|(_, words)| !words.trim().is_empty()).map(|(name, words)| (name.to_string(), words.to_string()));
    Record { id: id.to_string(), values: kept.collect() }
}

/// What a tab's strip says of `thing`, and how it stands when it is
/// something that runs: from the list of what runs (`running`), which
/// has every session and instance; a page's title is its file's; an
/// artifact is named with its instance.
fn named(thing: &Thing, running: &[Record], ui: &Ui) -> (String, Option<String>) {
    let runs = |id: &str| running.iter().find(|one| one.id == id);
    match thing.kind {
        Kind::Session | Kind::Instance => match runs(&thing.id) {
            Some(one) => (one.words("name").to_string(), one.some("state").map(|state| state.to_string())),
            None => (thing.id.clone(), None),
        },
        Kind::Artifact => {
            let (instance, artifact) = thing.id.split_once('/').unwrap_or((&thing.id, ""));
            let whose = runs(instance).map_or(instance.to_string(), |one| one.words("name").to_string());
            (format!("{artifact} ({whose})"), None)
        }
        Kind::Page => {
            let way: Vec<String> = ui.way(&thing.id).iter().map(|page| page.title()).collect();
            (if way.is_empty() { thing.id.clone() } else { way.join(" / ") }, None)
        }
    }
}

/// The object `pane-tabs`: every tab of every pane, in reading order.
pub fn tabs(layout: &Layout, running: &[Record], ui: &Ui) -> Vec<Record> {
    let mut records = Vec::new();
    for (pane, held) in layout.panes().into_iter().enumerate() {
        for (place, thing) in held.tabs.iter().enumerate() {
            let (name, state) = named(thing, running, ui);
            let shown = if place == held.shown { "yes" } else { "" };
            let focused = if pane == layout.focus { "yes" } else { "" };
            records.push(record(
                &thing.written(),
                &[("name", &name), ("kind", thing.kind.word()), ("thing", &thing.id), ("pane", &(pane + 1).to_string()), ("state", state.as_deref().unwrap_or_default()), ("shown", shown), ("focused", focused)],
            ));
        }
    }
    records
}

/// The object `panes`: every pane, in reading order, by its number.
pub fn panes(layout: &Layout, running: &[Record], ui: &Ui) -> Vec<Record> {
    let pane = |(index, held): (usize, &super::Pane)| {
        let number = (index + 1).to_string();
        let shown = held.showing().map(|thing| named(thing, running, ui));
        let (shows, state) = shown.unwrap_or_default();
        let focused = if index == layout.focus { "yes" } else { "" };
        record(&number, &[("name", &number), ("tabs", &held.tabs.len().to_string()), ("shows", &shows), ("state", state.as_deref().unwrap_or(AT_REST)), ("focused", focused)])
    };
    layout.panes().into_iter().enumerate().map(pane).collect()
}

/// The object `pane-empty`: what a pane with no tab says, and the keys
/// that open the command palette here, when a chord is bound to it.
pub fn empty(keys: &[InForce], mac: bool, language: &Language) -> Vec<Record> {
    let chord = crate::keys::chord_for(keys, crate::palette::OPEN, mac).unwrap_or_default();
    vec![record("pane-empty", &[("title", language.say(word::WORKSPACE_NOTHING_OPEN)), ("about", language.say(word::WORKSPACE_ABOUT_NOTHING)), ("keys", &chord)])]
}

/// The thing the focused pane shows, as the list of what runs names it:
/// its id, when it is a session or an instance.
pub fn in_front(layout: &Layout) -> Option<&str> {
    layout.focused().showing().filter(|thing| matches!(thing.kind, Kind::Session | Kind::Instance)).map(|thing| thing.id.as_str())
}

/// The records of one thing a pane shows, by the object each is of.
pub type Held = Vec<(&'static str, Vec<Record>)>;

/// The workspace as the state has it now: the layout, without what is
/// gone, and the records of each instance and artifact a pane shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Read {
    pub layout: Layout,
    pub held: Vec<(Thing, Held)>,
}

impl Read {
    /// The records held for `thing`; none for one that needs none (a
    /// session's terminal, a page).
    pub fn of(&self, thing: &Thing) -> &[(&'static str, Vec<Record>)] {
        self.held.iter().find(|(held, _)| held == thing).map_or(&[], |(_, records)| records)
    }
}

/// What a pane showing the instance `one` is drawn from: its panel (the
/// box that tells it more, and its buttons), its run, what it keeps in
/// front of itself, the picture it drew last, and its question when it
/// waits for a yes or no. As the instance page's objects are filled for
/// the open one (`live.rs`).
pub fn of_instance(one: &Instance, on: On, steered: &dyn Steered, seen: Option<&Result<Seen, String>>, language: &Language) -> Held {
    let here = steered.known_here(&one.instance.id);
    let turns = instances::with_growing(instances::turns(&one.run, &steered.answered_by(&one.instance.id), language), one.growing.as_ref(), language);
    let artifacts = seen.map(|seen| instances::artifacts(on, Some(seen), language)).unwrap_or_default();
    let (newest, _) = pictures::records(&one.instance.id, language);
    vec![("turns", turns), ("artifacts", artifacts), ("newest-picture", newest), ("question", instances::question(one, on, language).into_iter().collect()), ("instance", vec![instances::panel(one, on, here.as_ref(), language)])]
}

/// The one card of `all` (an instance's artifacts, as its page lists
/// them) that is the artifact `name`; or one card saying it is not kept
/// now, or why the artifacts cannot be shown (a far server's).
pub fn one_artifact(all: Vec<Record>, name: &str, language: &Language) -> Vec<Record> {
    let wanted = format!("artifact-{name}");
    let said_instead = all.iter().all(|card| !card.id.starts_with("artifact-"));
    match all.iter().find(|card| card.id == wanted) {
        Some(card) => vec![card.clone()],
        None if said_instead && !all.is_empty() => all,
        None => vec![record("artifact-gone", &[("name", &language.fill(word::WORKSPACE_NO_ARTIFACT, &[("name", name)]))])],
    }
}

/// What the workspace is read from: the state, and what a reload has
/// read of the instances already.
pub struct From<'a> {
    pub store: &'a dyn Store,
    /// The instances the pages show and the person steers.
    pub steered: &'a dyn Steered,
    pub ui: &'a Ui,
    /// Those, as a page shows them, and where they run.
    pub shown: &'a [Instance],
    pub on: On<'a>,
    /// The instances kept here, whose artifacts this machine can look
    /// at, and every instance's card.
    pub wholes: &'a [Whole],
    pub cards: &'a [Summary],
    pub language: &'static Language,
}

/// Read the workspace: the layout kept in the store, without the tabs of
/// things that are gone, and what each pane's shown tab is drawn from.
/// What could not be read of the document goes in `notes`.
pub fn read(from: From, notes: &mut Vec<String>) -> Read {
    let From { store, steered, ui, shown, on, wholes, cards, language } = from;
    let (kept, problems) = super::written::read(store);
    notes.extend(problems);
    let layout = act::without_the_gone(&kept, store, steered, ui);
    // What an instance keeps in front of itself: of one kept here its files say it, of another what its computer said last.
    let seen_of = |id: &str| match wholes.iter().find(|whole| whole.instance.id == id).filter(|_| steered.known_here(id).is_some()) {
        Some(whole) => Some(crate::instances::seeing::for_page(store, &whole.instance, cards).0),
        None => pictures::seen_there(id).map(Ok),
    };
    let mut held = Vec::new();
    for thing in layout.panes().into_iter().filter_map(|pane| pane.showing()) {
        let records = match thing.kind {
            Kind::Instance => shown.iter().find(|one| one.instance.id == thing.id).map(|one| of_instance(one, on, steered, seen_of(&thing.id).as_ref(), language)),
            Kind::Artifact => {
                let (instance, name) = thing.id.split_once('/').unwrap_or((&thing.id, ""));
                Some(vec![("artifacts", one_artifact(instances::artifacts(on, seen_of(instance).as_ref(), language), name, language))])
            }
            Kind::Session | Kind::Page => None,
        };
        held.extend(records.map(|records| (thing.clone(), records)));
    }
    Read { layout, held }
}

/// What `dry --check` draws the workspace with: the sample layout of
/// `panes` panes, and the sample instance's records for whichever pane
/// shows it or its plan.
#[cfg(not(target_family = "wasm"))]
pub fn sample(panes: usize, shown: &[Instance], language: &Language) -> Read {
    let layout = super::sample(panes);
    let mut held = Vec::new();
    for thing in layout.panes().into_iter().filter_map(|pane| pane.showing()) {
        let records = match thing.kind {
            Kind::Instance => shown.iter().find(|one| one.instance.id == thing.id).map(|one| {
                let here = instances::sample_here();
                let turns = instances::turns(&one.run, &std::collections::BTreeMap::new(), language);
                let plan = one_artifact(instances::artifacts(On::ThisMachine, Some(&Ok(instances::sample_seen())), language), "plan", language);
                vec![("turns", turns), ("artifacts", plan), ("newest-picture", pictures::sample().0), ("question", instances::question(one, On::ThisMachine, language).into_iter().collect()), ("instance", vec![instances::panel(one, On::ThisMachine, Some(&here), language)])]
            }),
            Kind::Artifact => Some(vec![("artifacts", one_artifact(instances::artifacts(On::ThisMachine, Some(&Ok(instances::sample_seen())), language), "plan", language))]),
            Kind::Session | Kind::Page => None,
        };
        held.extend(records.map(|records| (thing.clone(), records)));
    }
    Read { layout, held }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;

    fn running() -> Vec<Record> {
        let (shown, kept) = crate::running::sample(12);
        crate::running::records(&shown, On::ThisMachine, &kept, Vec::new(), Some("helper-1"), &LANGUAGES[0])
    }

    fn said(record: &Record, names: &[&str]) -> Vec<String> {
        names.iter().map(|name| record.words(name).to_string()).collect()
    }

    #[test]
    fn every_tab_is_a_record_named_and_marked_as_its_thing_is_in_the_list_of_what_runs() {
        let ui = Ui::shipped();
        let tabs = tabs(&super::super::sample(4), &running(), ui);
        let ids: Vec<&str> = tabs.iter().map(|tab| tab.id.as_str()).collect();
        assert_eq!(ids, ["session:shell-1", "artifact:helper-1/plan", "page:settings/keys", "instance:helper-1", "session:claude-2"]);
        let names = ["name", "kind", "thing", "pane", "state", "shown", "focused"];
        assert_eq!(said(&tabs[0], &names), ["shell 1", "session", "shell-1", "1", "working", "yes", "yes"]);
        // An artifact and a page have no state; the second tab of a pane is not the shown one.
        assert_eq!(said(&tabs[1], &names), ["plan (helper 1)", "artifact", "helper-1/plan", "2", "", "yes", ""]);
        assert_eq!(said(&tabs[2], &names), ["Settings / Keys", "page", "settings/keys", "2", "", "", ""]);
        assert_eq!(said(&tabs[3], &names), ["helper 1", "instance", "helper-1", "3", "needs-you", "yes", ""]);
        assert_eq!(said(&tabs[4], &names), ["claude 2", "session", "claude-2", "3", "needs-you", "", ""]);
        // Each is a record its object takes.
        let place = ui.place("pane-tabs").unwrap();
        assert!(tabs.iter().all(|tab| place.check(&tab.values) == Ok(())));
    }

    #[test]
    fn every_pane_is_a_record_by_its_number_with_what_it_shows() {
        let ui = Ui::shipped();
        let panes = panes(&super::super::sample(4), &running(), ui);
        let names = ["name", "tabs", "shows", "state", "focused"];
        let all: Vec<Vec<String>> = panes.iter().map(|pane| said(pane, &names)).collect();
        assert_eq!(all[0], ["1", "1", "shell 1", "working", "yes"]);
        assert_eq!(all[1], ["2", "2", "plan (helper 1)", "waiting", ""]);
        assert_eq!(all[2], ["3", "2", "helper 1", "needs-you", ""]);
        // An empty pane shows nothing, and is at rest.
        assert_eq!(all[3], ["4", "0", "", "waiting", ""]);
        assert_eq!(panes.iter().map(|pane| pane.id.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "4"]);
        let place = ui.place("panes").unwrap();
        assert!(panes.iter().all(|pane| place.check(&pane.values) == Ok(())));
        // The stock layout: one pane, empty, with the focus.
        assert_eq!(said(&super::panes(&Layout::default(), &[], ui)[0], &names), ["1", "0", "", "waiting", "yes"]);
    }

    #[test]
    fn an_empty_pane_says_what_to_do_and_the_keys_that_open_the_palette() {
        let keys = crate::keys::in_force(&crate::store::Database::in_memory(), "Default", &mut Vec::new());
        let [on_a_mac] = empty(&keys, true, &LANGUAGES[0]).try_into().unwrap();
        assert_eq!((on_a_mac.id.as_str(), &*on_a_mac.words("title"), &*on_a_mac.words("keys")), ("pane-empty", "Nothing is open here", "cmd-k"));
        assert_eq!(&*empty(&keys, false, &LANGUAGES[0])[0].words("keys"), "ctrl-k");
        // With no chord bound to the palette, no keys are shown.
        assert_eq!(empty(&[], true, &LANGUAGES[0])[0].some("keys"), None);
    }

    #[test]
    fn a_pane_showing_an_artifact_shows_that_one_card_or_says_it_is_not_kept() {
        let all = instances::artifacts(On::ThisMachine, Some(&Ok(instances::sample_seen())), &LANGUAGES[0]);
        assert_eq!(all.len(), 2);
        let plan = one_artifact(all.clone(), "plan", &LANGUAGES[0]);
        assert_eq!((plan.len(), &*plan[0].words("name")), (1, "plan"));
        assert_eq!(&*one_artifact(all, "notes", &LANGUAGES[0])[0].words("name"), "No artifact called notes is kept now.");
        // A far server's are shown there: the one card that says so is what the pane shows.
        let there = instances::artifacts(On::Server("den"), None, &LANGUAGES[0]);
        assert_eq!(one_artifact(there.clone(), "plan", &LANGUAGES[0]), there);
    }

    #[test]
    fn the_sample_holds_the_records_of_each_instance_and_artifact_a_pane_shows() {
        let (shown, _) = crate::running::sample(12);
        let read = sample(4, &shown, &LANGUAGES[0]);
        let held: Vec<String> = read.held.iter().map(|(thing, records)| format!("{}: {}", thing.written(), records.iter().map(|(object, records)| format!("{object} {}", records.len())).collect::<Vec<_>>().join(", "))).collect();
        assert_eq!(held, ["artifact:helper-1/plan: artifacts 1", "instance:helper-1: turns 4, artifacts 1, newest-picture 1, question 1, instance 1"]);
        assert!(read.of(&Thing::new(Kind::Session, "shell-1")).is_empty());
        assert_eq!(in_front(&read.layout), Some("shell-1"));
    }
}
