//! parts.rs: the page Settings, Every part: the kinds, the things of one, and one thing to read, change, put
//! back, delete and copy. All of it is asked of the kinds (`kinds.rs`), and all that is done goes by the calls
//! every kind has, so nothing here names a kind: a new one is on the page once it is declared.
//!
//! ```text
//!   open_part ─► the document `parts` ─► Opened ─┬─ nothing ─► a line for each kind
//!                                                ├─ a kind ──► a line for each of its things, and a new one
//!                                                └─ a thing ─► its text, its values, and what can be done
//!   the form ─► live::save ─► `keep` ─► save      a value ─► `set` ─► set      the buttons ─► remove · confirm_ui · discard_ui
//! ```

use std::collections::{BTreeMap, BTreeSet};

use base64::Engine;
use dry_core::ui::{Language, Word, word};
use dry_core::{Preferences, Record};
use serde_json::{Value, json};

use crate::kinds::{self, Does, Kind, Thing, Want, Whose};
use crate::store::{Nothing, Store};
use crate::tools::trial::Trial;
use crate::{fonts, state, tools};

/// The page, as `--check` lays it out at each of its depths.
#[cfg(not(target_family = "wasm"))]
pub const PAGE: &str = "settings/every-part";
/// The document the page's own view is kept as.
const VIEW: &str = "parts";
/// A name nothing has, to ask a kind whether another can be made.
const ANOTHER: &str = "another-one";

/// Of a thing with more values than this, only those the person changed have a box each: the rest is in its text.
const MANY: usize = 300;

/// What the page has open: a kind, or an object for its records, and one of its things.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opened {
    pub kind: String,
    pub name: String,
}

impl Opened {
    pub fn read(store: &dyn Store) -> Opened {
        let kept = store.read(VIEW).map(|found| found.tree).unwrap_or_default();
        let word = |name: &str| kept["opened"][name].as_str().unwrap_or_default().to_string();
        Opened { kind: word("kind"), name: word("name") }
    }

    pub fn keep(&self, store: &dyn Store) -> Result<(), String> {
        store.write(VIEW, None, &json!({ "opened": { "kind": self.kind, "name": self.name } }), &Value::Null)
    }
}

/// The records of the page's objects.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// What is open, and what can be done with it.
    pub open: Vec<(String, String)>,
    pub lines: Vec<Record>,
    pub text: Vec<Record>,
    pub values: Vec<Record>,
}

fn values<const N: usize>(pairs: [(&str, String); N]) -> Vec<(String, String)> {
    pairs.into_iter().filter(|(_, words)| !words.is_empty()).map(|(name, words)| (name.to_string(), words)).collect()
}

/// What a kind is called, or the object whose records are shown.
fn title(say: &'static Language, kind: &Kind, object: Option<&str>) -> String {
    object.unwrap_or_else(|| kind.title(say)).to_string()
}

fn sign(whose: Whose) -> (&'static str, Word) {
    match whose {
        Whose::Shipped => ("shipped", word::PARTS_SHIPPED),
        Whose::Yours => ("yours", word::PARTS_YOURS),
        Whose::Changed => ("changed", word::PARTS_CHANGED),
    }
}

impl Shown {
    pub fn of(store: &dyn Store, opened: &Opened, say: &'static Language) -> Shown {
        if opened.kind.is_empty() {
            return kinds_shown(store, say);
        }
        let (kind, _) = kinds::one(&opened.kind, &opened.name);
        let object = (kind.is_an_object(&opened.kind)).then_some(opened.kind.as_str()).filter(|name| *name != kind.name);
        let of = Of { store, say, kind, object, opened };
        let mut why = String::new();
        if !opened.name.is_empty() {
            match (kind.read)(store, &of.own(&opened.name)) {
                Ok(thing) => return of.one(thing),
                // One that is gone, or is broken: its kind's things, and why.
                Err(problem) if of.names().iter().any(|(name, _)| *name == opened.name) => why = say.fill(word::PARTS_BROKEN, &[("why", &problem)]),
                Err(_) if of.taken_away().contains(&opened.name) => return of.one_taken_away(),
                Err(_) => {}
            }
        }
        of.things(why)
    }
}

/// A line for each kind there is.
fn kinds_shown(store: &dyn Store, say: &'static Language) -> Shown {
    let line = |kind: &Kind| {
        let theirs = (kind.theirs)(store).len();
        let about = kind.said(say);
        let about = if theirs == 0 { about.to_string() } else { format!("{} · {about}", say.fill(word::PARTS_COUNT, &[("count", &theirs.to_string())])) };
        let state = if theirs == 0 { "shipped" } else { "yours" };
        Record { id: kind.name.to_string(), values: values([("name", title(say, kind, None)), ("about", about), ("state", state.to_string()), ("kind", kind.name.to_string())]) }
    };
    Shown { open: values([("note", say.say(word::PARTS_ABOUT).to_string())]), lines: kinds::EVERY.iter().map(line).collect(), ..Shown::default() }
}

/// A kind that is open, and who asks.
struct Of<'a> {
    store: &'a dyn Store,
    say: &'static Language,
    kind: &'static Kind,
    /// The object whose records are its things.
    object: Option<&'a str>,
    opened: &'a Opened,
}

impl Of<'_> {
    /// The name the kind has for the thing listed as `name`: `projects/dry`.
    fn own(&self, name: &str) -> String {
        self.object.map_or(name.to_string(), |object| format!("{object}/{name}"))
    }

    fn names(&self) -> Vec<(String, String)> {
        (self.kind.list)(self.store, self.object.unwrap_or_default()).unwrap_or_default()
    }

    /// Those that ship and the person took away. (The records' objects are no things of their own.)
    fn taken_away(&self) -> Vec<String> {
        if self.kind.is_an_object("") && self.object.is_none() { Vec::new() } else { self.kind.taken_away(&self.names(), self.object) }
    }

    fn has(&self, does: Does) -> bool {
        self.kind.calls.contains(&does)
    }

    /// The things of the kind, and a form for a new one.
    fn things(&self, why: String) -> Shown {
        let theirs = (self.kind.theirs)(self.store);
        let line = |(name, words): (String, String)| {
            // An object is opened for its records.
            let is_an_object = self.kind.is_an_object(&name) && self.object.is_none();
            let (state, whose) = sign(self.kind.whose(&theirs, &self.own(&name)));
            let whose = if is_an_object { "" } else { self.say.say(whose) };
            let about = [whose, &words].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · ");
            let (kind, thing) = if is_an_object { (name.clone(), String::new()) } else { (self.opened.kind.clone(), name.clone()) };
            Record { id: name.clone(), values: values([("name", name), ("about", about), ("state", state.to_string()), ("kind", kind), ("thing", thing)]) }
        };
        let away = |name: String| Record { id: name.clone(), values: values([("name", name.clone()), ("about", self.say.say(word::PARTS_GONE).to_string()), ("state", "gone".to_string()), ("kind", self.opened.kind.clone()), ("thing", name)]) };
        let (back, back_kind) = match self.object {
            Some(_) => (title(self.say, self.kind, None), self.kind.name.to_string()),
            None => (self.say.say(word::PARTS_ALL).to_string(), String::new()),
        };
        let new = self.new_text().map(|text| Record { id: format!("new {}", self.opened.kind), values: values([("title", self.say.say(word::PARTS_NEW).to_string()), ("about", self.say.say(word::PARTS_NEW_ABOUT).to_string()), ("text", text), ("save", self.say.say(word::PARTS_SAVE).to_string())]) });
        let about = if self.object.is_none() { self.kind.said(self.say).to_string() } else { String::new() };
        Shown {
            open: values([("title", title(self.say, self.kind, self.object)), ("about", about), ("warning", why), ("back", format!("← {back}")), ("back-kind", back_kind)]),
            lines: self.names().into_iter().map(line).chain(self.taken_away().into_iter().map(away)).collect(),
            text: new.into_iter().collect(),
            ..Shown::default()
        }
    }

    /// The text a new one begins with, where one can be made here.
    fn new_text(&self) -> Option<String> {
        let (kind, example) = (self.kind, &self.kind.example);
        if !self.has(Does::Save) || (kind.is_an_object("") && self.object.is_none()) {
            return None;
        }
        // (Where any name is read as the one there is, there is no other to make.)
        let is_free = (kind.read)(self.store, &self.own(ANOTHER)).is_err();
        let can = |name: &str| kind.planned(self.store, name, &Want::text(example.text)).is_ok();
        let is_an_example = !(kind.ships)().iter().any(|name| name == example.name);
        if !is_free || !(can(ANOTHER) || (is_an_example && can(example.name))) {
            return None;
        }
        // What a record holds is in its object.
        let place = self.object.and_then(|object| state::ui(self.store, &mut Vec::new()).place(object).ok().map(|place| place.values.iter().map(|(name, _)| format!("{name}: \n")).collect()));
        Some(place.unwrap_or_else(|| example.text.to_string()))
    }

    /// One that ships and was taken away: its text as it ships, and the way to have it back, which is to save it.
    fn one_taken_away(&self) -> Shown {
        let (say, name) = (self.say, self.opened.name.clone());
        let text = (self.kind.read)(&Nothing, &self.own(&name)).unwrap_or_default().text;
        let form = Record { id: format!("{} {name}", self.opened.kind), values: values([("name", name.clone()), ("text", text), ("save", say.say(word::PARTS_PUT_BACK).to_string())]) };
        let open = values([("title", name), ("about", say.say(word::PARTS_GONE_ABOUT).to_string()), ("back", format!("← {}", title(say, self.kind, self.object))), ("back-kind", self.opened.kind.clone())]);
        Shown { open, text: vec![form], ..Shown::default() }
    }

    /// One thing.
    fn one(&self, thing: Thing) -> Shown {
        let (store, say, kind, name) = (self.store, self.say, self.kind, self.own(&self.opened.name));
        let whose = kind.whose(&(kind.theirs)(store), &name);
        let waits = kind.waiting(store, &name);
        let goes = waits.as_ref().is_some_and(|text| text.trim().is_empty());
        let text = waits.clone().filter(|_| !goes).unwrap_or_else(|| thing.text.clone());
        let is_kept_here = self.has(Does::Save) && kind.planned(store, &name, &Want::text(&text)).is_ok();
        let note = match (self.has(Does::Save), is_kept_here) {
            (true, false) => say.say(word::PARTS_COPY_ONLY),
            (false, _) if !self.has(Does::Set) => say.say(word::PARTS_ONLY_READ),
            _ => "",
        };
        let note = [say.say(sign(whose).1), note].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(". ");
        let form = self.has(Does::Save).then(|| Record {
            id: format!("{} {}", self.opened.kind, self.opened.name),
            values: values([("name", if is_kept_here { self.opened.name.clone() } else { String::new() }), ("text", text.clone()), ("save", say.say(word::PARTS_SAVE).to_string())]),
        });
        let mut open = values([
            ("title", self.opened.name.clone()),
            ("about", note),
            ("said", if thing.text.is_empty() { say.say(word::PARTS_NOTHING_SET).to_string() } else { String::new() }),
            ("back", format!("← {}", title(say, kind, self.object))),
            ("back-kind", self.opened.kind.clone()),
            ("kind", self.opened.kind.clone()),
            ("name", self.opened.name.clone()),
            ("shown", if form.is_none() { thing.text.clone() } else { String::new() }),
            ("copy", if text.is_empty() { String::new() } else { say.say(word::PARTS_COPY).to_string() }),
            ("text", text.clone()),
        ]);
        if let Some(waits) = &waits {
            open.extend(self.waiting(&name, waits, goes));
        } else if self.has(Does::Remove) {
            open.extend(self.removing(&name));
        }
        let rows = self.values_of(&name, &thing);
        let heading = if rows.is_empty() { Vec::new() } else { values([("values", say.say(word::PARTS_VALUES).to_string()), ("values-about", say.say(word::PARTS_VALUES_ABOUT).to_string())]) };
        open.extend(heading);
        Shown { open, text: form.into_iter().collect(), values: rows, ..Shown::default() }
    }

    /// A change that waits: what it does, and its two buttons.
    fn waiting(&self, name: &str, text: &str, goes: bool) -> Vec<(String, String)> {
        let want = if goes { Want::Gone } else { Want::text(text) };
        let (can, changes) = match self.kind.planned(self.store, name, &want) {
            // (Its first line says which calls keep it and drop it: here two buttons do.)
            Ok(plan) => (plan.refused.is_none(), plan.waits.and_then(|(_, said)| said.split_once('\n').map(|(_, changes)| changes.to_string())).unwrap_or_default()),
            Err(why) => (false, why),
        };
        let say = |word: Word| self.say.say(word).to_string();
        values([("waits", say(if goes { word::PARTS_WAITS_GONE } else { word::PARTS_WAITS })), ("changes", changes), ("change", crate::state::change_id(text)), ("keep", if can { say(word::PARTS_KEEP) } else { String::new() }), ("drop", say(word::PARTS_DROP))])
    }

    /// What taking it away would do: nothing where it cannot be; who uses it, where that is why. It is done on
    /// a trial, so whether one that ships is there again is seen, not guessed.
    fn removing(&self, name: &str) -> Vec<(String, String)> {
        let Ok(plan) = self.kind.planned(self.store, name, &Want::Gone) else { return Vec::new() };
        let say = |word: Word| self.say.say(word).to_string();
        if let Some(why) = &plan.refused {
            return values([("used", say(word::PARTS_USED)), ("used-by", why.clone())]);
        }
        let trial = Trial::over(self.store);
        if plan.keep(&trial).is_err() {
            return Vec::new();
        }
        let is_there_again = (self.kind.read)(&trial, name).is_ok();
        if is_there_again && trial.changes().is_empty() {
            return Vec::new();
        }
        let press = say(if is_there_again { word::PARTS_PUT_BACK } else { word::PARTS_DELETE });
        // One that waits is asked about on the page itself.
        if plan.waits.is_some() {
            return values([("take-away", press)]);
        }
        let about = self.say.fill(match (is_there_again, (self.kind.ships)().iter().any(|one| one == name)) {
            (true, _) => word::PARTS_PUT_BACK_ABOUT,
            (_, true) => word::PARTS_DELETE_SHIPPED_ABOUT,
            _ => word::PARTS_DELETE_ABOUT,
        }, &[("name", &self.opened.name)]);
        // (Not what the plan says when it is done: here nothing is done yet.)
        let goes_too = plan.goes_too.map(|(words, names)| if names.is_empty() { say(words) } else { self.say.fill(words, &[("names", &names)]) });
        let then = goes_too.into_iter().chain(plan.gains).collect::<Vec<_>>().join("\n");
        values([("remove", press), ("remove-about", about), ("remove-then", then)])
    }

    /// The values it has once the person's own is gone; none, where nothing of it is theirs. (Seen on a trial.)
    fn as_shipped(&self, name: &str) -> Option<BTreeSet<(String, String)>> {
        let trial = Trial::over(self.store);
        self.kind.planned(self.store, name, &Want::Gone).ok()?.keep(&trial).ok()?;
        Some((self.kind.read)(&trial, name).unwrap_or_default().every_value().into_iter().collect())
    }

    /// Its values, each to be set by itself, where they can be.
    fn values_of(&self, name: &str, thing: &Thing) -> Vec<Record> {
        if !self.has(Does::Set) {
            return Vec::new();
        }
        let mut every = match self.kind.set_by {
            Some(_) => vec![(name.to_string(), thing.text.clone())],
            None => thing.every_value(),
        };
        if every.len() > MANY {
            let ships = self.as_shipped(name);
            every.retain(|one| ships.as_ref().is_some_and(|ships| !ships.contains(one)));
        }
        let can = |(key, value): &(String, String)| self.kind.set_by.is_some() || self.kind.planned(self.store, name, &Want::Value { key: key.clone(), value: Some(value.clone()) }).is_ok();
        // (One that ships alone may take no value: its first says so for all.)
        if !every.iter().any(can) {
            return Vec::new();
        }
        every.into_iter().map(|(key, value)| Record { id: key.clone(), values: values([("name", key), ("value", value)]) }).collect()
    }
}

// ── What the page keeps ──────────────────────────────────────────────────

fn language(store: &dyn Store) -> &'static Language {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    state::read_themes(store).0.with_preferences(&preferences, &fonts::installed()).0.language
}

/// Keep what stands in the form, under the name given there, and open it. A name of its own makes another one:
/// never over one that is there, which was not what the person looked at.
pub fn keep(store: &dyn Store, name: &str, text: &str) -> Result<String, String> {
    let (opened, say, name) = (Opened::read(store), language(store), name.trim());
    if name.is_empty() || opened.kind.is_empty() {
        return Err(say.say(word::PARTS_NEEDS_A_NAME).to_string());
    }
    let is_another = name != opened.name;
    if is_another && kinds::read(store, &opened.kind, name, None).is_ok() {
        return Err(say.fill(word::PARTS_TAKEN, &[("name", name)]));
    }
    // More than one call may be needed: all are tried before any is made.
    kept(&Trial::over(store), &opened, name, text, is_another)?;
    let said = kept(store, &opened, name, text, is_another)?;
    let (kind, object) = kinds::named(&opened.kind);
    let listed = (kind.list)(store, object.unwrap_or_default()).unwrap_or_default();
    // (A theme is found by its name in other letters too: it is opened by the one it has.)
    let named = listed.iter().map(|(known, _)| known).find(|known| *known == name).or_else(|| listed.iter().map(|(known, _)| known).find(|known| dry_core::plain(known) == dry_core::plain(name)));
    Opened { name: named.map_or(name, String::as_str).to_string(), ..opened }.keep(store)?;
    Ok(said)
}

fn kept(store: &dyn Store, opened: &Opened, name: &str, text: &str, is_another: bool) -> Result<String, String> {
    let (kind, own) = kinds::one(&opened.kind, &opened.name);
    let had = (kind.read)(store, &own).unwrap_or_default();
    let files: BTreeMap<String, String> = had.files.iter().filter(|(file, _)| is_another && file.rsplit_once('.').is_some_and(|(picture, _)| text.contains(picture))).map(|(file, bytes)| (file.clone(), base64::engine::general_purpose::STANDARD.encode(bytes))).collect();
    let said = tools::call(store, "save", json!({ "kind": opened.kind, "name": name, "text": text, "files": files }))?;
    // Where a text is set over what is there, a line that is gone from it is a value to take away.
    if kind.is_over && !is_another {
        let now = Thing { text: text.to_string(), ..Thing::default() }.every_value();
        for (key, _) in had.every_value().iter().filter(|(key, _)| !now.iter().any(|(known, _)| known == key)) {
            tools::call(store, "set", json!({ "address": format!("{}/{name}#{key}", opened.kind), "value": null }))?;
        }
    }
    Ok(said)
}

/// Set one value of the thing that is open; left empty, it is taken away.
pub fn set(store: &dyn Store, key: &str, value: &str) -> Result<String, String> {
    let opened = Opened::read(store);
    // One that is a value itself is pointed at by its key alone.
    let is_its_own = kinds::named(&opened.kind).0.set_by.is_some();
    let address = if is_its_own { format!("{}#{key}", opened.kind) } else { format!("{}/{}#{key}", opened.kind, opened.name) };
    tools::call(store, "set", json!({ "address": address, "value": (!value.trim().is_empty()).then_some(value) }))
}

/// The page as it can stand, over what is kept in `store`: the kinds, and of each its things, its example as
/// the person's own, one that ships, and one that ships and was taken away. Nothing is written.
#[cfg(not(target_family = "wasm"))]
pub fn samples(store: &dyn Store) -> Vec<Shown> {
    let trial = Trial::over(store);
    let mut opened = vec![Opened::default()];
    for kind in &kinds::EVERY {
        let (example, ships) = (&kind.example, (kind.ships)());
        // (What an object holds goes by the object's name.)
        let open = |own: &str| {
            let (kind, name) = own.split_once('/').filter(|_| kind.is_an_object("")).unwrap_or((kind.name, own));
            Opened { kind: kind.to_string(), name: name.to_string() }
        };
        let made = open(example.name);
        // Saved twice, so of a kind whose changes wait there is one that does. (What cannot be is left out: where
        // the store has one of that name, that one is shown.)
        for text in [example.text.to_string(), example.text.replace("One", "Another")] {
            let _ = tools::call(&trial, "save", json!({ "kind": made.kind, "name": made.name, "text": text }));
        }
        let away = ships.last().map(|own| open(own));
        if let Some(away) = &away {
            let _ = tools::call(&trial, "remove", json!({ "kind": away.kind, "name": away.name }));
        }
        let list = Opened { name: String::new(), ..made.clone() };
        for one in [open(""), list, made].into_iter().chain(ships.first().map(|own| open(own))).chain(away) {
            if !opened.contains(&one) {
                opened.push(one);
            }
        }
    }
    opened.iter().map(|opened| Shown::of(&trial, opened, &dry_core::ui::LANGUAGES[0])).collect()
}

#[cfg(all(test, not(target_family = "wasm")))]
#[path = "parts/tests.rs"]
mod tests;
