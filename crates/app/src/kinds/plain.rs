//! plain.rs: the kinds that are a few lines each: the prompt, the model files, the preferences and the
//! records of objects.

use std::collections::BTreeMap;

use dry_core::ui::{Data, Place, Ui, outline, prompt};
use dry_core::{Document, Preferences, Record, Records, off_a_line, on_a_line};
use serde_json::{Value, json};

use super::{Plan, Step, Thing, Want};
use crate::instances::models;
use crate::store::Store;
use crate::state;

fn only(text: String) -> Thing {
    Thing { text, ..Thing::default() }
}

/// `name: words` lines, with or without a list's dash.
pub fn pairs(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut pairs = Vec::new();
    for line in text.lines().map(|line| line.trim().trim_start_matches("- ")).filter(|line| !line.is_empty()) {
        let (name, words) = line.split_once(':').ok_or_else(|| format!("`{line}` is not `value: words`"))?;
        pairs.push((name.trim().to_string(), off_a_line(words.trim())));
    }
    Ok(pairs)
}

// ── The prompt ───────────────────────────────────────────────────────────

/// How the one prompt is listed.
pub const ONE: &str = "prompt";

pub fn prompts(_: &dyn Store) -> Result<Vec<(String, String)>, String> {
    Ok(vec![(ONE.to_string(), String::new())])
}

pub fn their_prompt(store: &dyn Store) -> Vec<String> {
    let is_theirs = matches!(state::read_text(store, crate::prompt::FILE), Ok(Some(_)));
    is_theirs.then(|| ONE.to_string()).into_iter().collect()
}

pub fn prompt(store: &dyn Store) -> Result<Thing, String> {
    let theirs = state::read_text(store, crate::prompt::FILE)?;
    Ok(only(theirs.unwrap_or_else(|| include_str!("../../../../ui/prompt.md").to_string())))
}

pub fn prompt_plan(store: &dyn Store, want: &Want) -> Result<Plan, String> {
    let file = crate::prompt::FILE;
    let Want::Text { text, .. } = want else {
        if state::read_text(store, file)?.is_none() {
            return Err(format!("{file}: there is none of your own; the app's own prompt is used"));
        }
        return Ok(Plan { steps: vec![Step::Remove(file.to_string())], said: format!("{file}: taken away; the app's own prompt is used from the next terminal on"), ..Plan::default() });
    };
    prompt::read(file, text).map_err(|problems| problems.join("\n"))?;
    Ok(Plan { steps: vec![Step::Write(file.to_string(), text.clone().into())], said: format!("{file}: kept; a terminal opened from now on shows it"), ..Plan::default() })
}

// ── The models ───────────────────────────────────────────────────────────

pub fn ships_models() -> Vec<String> {
    dry_core::models::shipped().iter().map(|model| model.id.clone()).collect()
}

pub fn models(store: &dyn Store) -> Vec<(String, String)> {
    let theirs = models::names_of_files(store);
    // (One of theirs by the name of one the app knows stands in its place.)
    let shipped = ships_models().into_iter().filter(|name| !theirs.contains(name)).collect::<Vec<_>>();
    shipped.into_iter().chain(theirs).map(|name| (name, String::new())).collect()
}

pub fn model(store: &dyn Store, name: &str) -> Result<Thing, String> {
    let theirs = if models::check_name(name).is_ok() { state::read_text(store, &models::model_file(name))? } else { None };
    let text = theirs.or_else(|| dry_core::models::shipped_text(name).map(str::to_string));
    text.map(only).ok_or_else(|| format!("{name}: there is no model file by that name"))
}

pub fn model_plan(store: &dyn Store, name: &str, want: &Want) -> Result<Plan, String> {
    let file = models::model_file(name);
    let kept = || {
        models::check_name(name)?;
        state::read_text(store, &file)?.ok_or_else(|| format!("{name}: there is no model file of your own by that name"))
    };
    let text = match want {
        Want::Gone => {
            kept()?;
            return Ok(Plan { said: format!("{file}: taken away"), steps: vec![Step::Remove(file)], ..Plan::default() });
        }
        Want::Text { text, .. } => text.clone(),
        Want::Value { key, value } => {
            let kept = kept()?;
            let section = if dry_core::models::is_endpoint(&kept) { "endpoint" } else { "model" };
            let line = value.as_ref().map(|value| format!("- {key}: {}", on_a_line(value.trim())));
            outline::set(&kept, section, |one| one == key, line.as_deref())
        }
    };
    let said = models::checked(name, &text)?;
    Ok(Plan { steps: vec![Step::Write(file, text.into())], said, ..Plan::default() })
}

pub fn model_used_by(store: &dyn Store, name: &str) -> Vec<String> {
    let picked = state::read_or_new::<Preferences>(store, state::PREFERENCES).models;
    let roles = [(picked.listen, "listens"), (picked.speak, "reads aloud"), (picked.think, "thinks in the chat")];
    let of_the_app = roles.into_iter().filter(|(model, _)| model.as_deref() == Some(name)).map(|(_, does)| format!("{name}: it {does}; pick another first, then remove it"));
    let instances = crate::instances::all(store, &mut Vec::new());
    let of_an_instance = instances.iter().filter(|one| one.instance.model == name).map(|one| format!("{name}: the instance {} asks it; have it ask another first, then remove it", one.instance.id));
    of_the_app.chain(of_an_instance).collect()
}

// ── The preferences ──────────────────────────────────────────────────────

/// Those `set_preferences` takes as one word each, and the section each is kept in.
const PREFERENCES: [(&str, &str); 12] = [
    ("theme", "look"),
    ("variation", "look"),
    ("font", "look"),
    ("language", "look"),
    ("page", "view"),
    ("opens", "view"),
    ("pet", "view"),
    ("reactions", "view"),
    ("saving", "view"),
    ("engine", "view"),
    ("instance", "view"),
    ("session", "view"),
];

/// Every preference with its value, the ones left as shipped too. A value of the person's own over any
/// theme, and how the app speaks, by its section: `dark.color-accent`, `voice.speed`. One that is not
/// picked, and has no value of its own then, has none.
pub fn preferences(store: &dyn Store) -> Vec<(String, String)> {
    let kept: Preferences = state::read_or_new(store, state::PREFERENCES);
    let (tree, defaults) = (kept.to_tree(), kept.defaults());
    let words = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
    let one = |(name, section): &(&str, &str)| {
        let value = tree[section].get(name).or_else(|| defaults[section].get(name));
        (name.to_string(), value.map(words).unwrap_or_default())
    };
    let within = |section: &str| tree[section].as_object().into_iter().flatten().map(|(name, value)| (format!("{section}.{name}"), words(value))).collect::<Vec<_>>();
    PREFERENCES.iter().map(one).chain(["voice", "light", "dark"].into_iter().flat_map(within)).collect()
}

/// Those that are set, not as shipped.
pub fn their_preferences(store: &dyn Store) -> Vec<String> {
    let kept: Preferences = state::read_or_new(store, state::PREFERENCES);
    let tree = kept.to_tree();
    let is_set = |name: &String| match PREFERENCES.iter().find(|(known, _)| known == name) {
        Some((name, section)) => tree[section].get(name).is_some_and(|value| !value.is_null()),
        None => true,
    };
    preferences(store).into_iter().map(|(name, _)| name).filter(is_set).collect()
}

/// `look.theme` is `theme`, as the file has it in the section `look`.
fn bare(name: &str) -> &str {
    let name = name.trim();
    let inside = name.split_once('.').filter(|(section, name)| PREFERENCES.contains(&(name, section)));
    inside.map_or(name, |(_, name)| name)
}

pub fn preference(store: &dyn Store, name: &str) -> Result<Thing, String> {
    let all = preferences(store);
    let found = all.iter().find(|(known, _)| known == bare(name));
    found.map(|(_, words)| Thing { text: words.clone(), note: "nothing picked".to_string(), ..Thing::default() }).ok_or_else(|| format!("{name}: not a preference that is set ({})", all.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")))
}

/// The tool that sets this one, and what it is given: a text of nothing for one taken away.
pub fn set_by(name: &str, value: Option<&str>) -> Result<(&'static str, Value), String> {
    let (name, given) = (bare(name), value.unwrap_or_default());
    match name.split_once('.') {
        Some(("voice", one)) => Ok(("set_voice", json!({ one.replace('-', "_"): given }))),
        Some((variation @ ("light" | "dark"), token)) => Ok(("set_preferences", json!({ "values": [{ "variation": variation, "token": token, "value": given }] }))),
        None if PREFERENCES.iter().any(|(known, _)| *known == name) => Ok(("set_preferences", json!({ name: given }))),
        _ => Err(format!("{name}: not a preference ({}, voice.…, light.…, dark.…)", PREFERENCES.map(|(name, _)| name).join(", "))),
    }
}

// ── The records ──────────────────────────────────────────────────────────

/// What the app fills itself and an agent may know all the same: what the app may do here,
/// and which of its tools an agent may call.
pub const READ_ONLY: [&str; 2] = ["permissions", "tool-marks"];

/// The objects whose records are kept, not filled by the app as it runs.
pub fn kept_objects(ui: &Ui) -> Vec<&str> {
    ui.places().iter().filter(|place| !place.live).map(|place| place.name.as_str()).collect()
}

/// Every record the app ships of an object it keeps.
pub fn ships_records() -> Vec<String> {
    let ui = Ui::shipped();
    let data = Data::new(ui, |_| Vec::new());
    kept_objects(ui).into_iter().flat_map(|object| data.records(object).iter().map(move |record| format!("{object}/{}", record.id)).collect::<Vec<_>>()).collect()
}

/// What a record holds as it ships, by the names of its values.
fn shipped_values(ui: &Ui, object: &str, id: &str) -> Option<Vec<(String, String)>> {
    let data = Data::new(ui, |_| Vec::new());
    let mut values = data.records(object).iter().find(|record| record.id == id)?.values.clone();
    values.sort();
    Some(values)
}

/// Every record that is kept, by its object's name and its own.
pub fn their_records(store: &dyn Store) -> Vec<String> {
    let ui = state::ui(store, &mut Vec::new());
    // (One with no values is the mark that a shipped one was removed.)
    let of = |place: &Place| state::read_or_new::<Records>(store, &state::data_name(place)).records.into_iter().filter(|record| !record.values.is_empty()).map(|record| format!("{}/{}", place.name, record.id)).collect::<Vec<_>>();
    ui.places().iter().filter(|place| !place.live).flat_map(|place| of(place)).collect()
}

/// The records of `object`, those that ship and those kept. What the app fills itself is not
/// read here, but for `READ_ONLY`: among it is what only the person may see, such as a pairing code.
fn records_of(store: &dyn Store, object: &str) -> Result<Vec<Record>, String> {
    if READ_ONLY.contains(&object) {
        return Ok(state::load(store, &[]).data.records(object).to_vec());
    }
    let ui = state::ui(store, &mut Vec::new());
    if !kept_objects(&ui).contains(&object) {
        return Err(format!("{object}: not a kind, nor an object whose records are kept. app.list() gives both."));
    }
    let data = Data::new(&ui, |place| state::read_or_new::<Records>(store, &state::data_name(place)).records);
    Ok(data.records(object).to_vec())
}

/// The records of an object; with none named, the objects that have some.
pub fn records(store: &dyn Store, object: &str) -> Result<Vec<(String, String)>, String> {
    if object.is_empty() {
        let ui = state::ui(store, &mut Vec::new());
        return Ok(kept_objects(&ui).into_iter().map(|object| (object.to_string(), String::new())).collect());
    }
    let words = |record: &Record| record.values.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>().join(", ");
    Ok(records_of(store, object)?.iter().map(|record| (record.id.clone(), words(record))).collect())
}

fn found(store: &dyn Store, object: &str, id: &str) -> Result<Record, String> {
    records_of(store, object)?.into_iter().find(|record| record.id == id).ok_or_else(|| format!("{id}: no such record in {object}"))
}

fn lines(values: impl Iterator<Item = (String, String)>) -> String {
    values.map(|(name, words)| format!("{name}: {}", on_a_line(&words))).collect::<Vec<_>>().join("\n")
}

/// `projects/dry`, as the object and the id; `films/The Thing` is `the-thing` there.
fn parts(name: &str) -> (&str, String) {
    let (object, id) = name.split_once('/').unwrap_or((name, ""));
    (object, dry_core::plain(id))
}

pub fn record(store: &dyn Store, name: &str) -> Result<Thing, String> {
    let (object, id) = parts(name);
    // (By its own letters too: a file edited by hand may have any.)
    let as_written = name.split_once('/').map_or("", |(_, id)| id);
    Ok(only(lines(found(store, object, as_written).or_else(|_| found(store, object, &id))?.values.into_iter())))
}

pub fn record_plan(store: &dyn Store, name: &str, want: &Want) -> Result<Plan, String> {
    let (object, id) = parts(name);
    let ui = state::ui(store, &mut Vec::new());
    let place = ui.place(object)?;
    if place.live {
        return Err(format!("{object}: the app fills it while it runs; nothing is saved there"));
    }
    let file = state::data_name(place);
    let mut kept: Records = state::changeable(state::read_or_new(store, &file))?;
    // (One of other letters alone has no name to be kept by: the next free number, as for one with none.)
    let id = id.as_str();
    let said = match want {
        Want::Gone => {
            found(store, object, id)?;
            let is_theirs = kept.remove(id);
            match place.ships(id) {
                true if is_theirs => format!("{id}: as the app ships it again"),
                // One the app ships is in the app: that it was removed is kept.
                true => {
                    kept.keep(Record { id: id.to_string(), values: Vec::new() });
                    format!("{id}: removed")
                }
                false => format!("{id}: removed"),
            }
        }
        Want::Value { key, value } => {
            let mut values: BTreeMap<String, String> = found(store, object, id)?.values.into_iter().collect();
            match value {
                Some(value) => values.insert(key.clone(), value.clone()),
                None => values.remove(key),
            };
            return record_plan(store, name, &Want::text(&lines(values.into_iter())));
        }
        Want::Text { text, .. } => {
            // A box left blank is a value not given.
            let values: Vec<(String, String)> = pairs(text)?.into_iter().filter(|(_, words)| !words.trim().is_empty()).collect::<BTreeMap<_, _>>().into_iter().collect();
            let values = place.kept(&values)?;
            let taken = |id: &str| place.ships(id) || kept.records.iter().any(|record| record.id == id);
            let free = || (1..).map(|n| format!("{}-{n}", place.name)).find(|id| !taken(id)).expect("some number is free");
            let id = if id.is_empty() { free() } else { id.to_string() };
            // Given as it ships, there is nothing of the person's to keep: one that was removed is there again.
            match shipped_values(&ui, object, &id).is_some_and(|ships| ships == values) {
                true => {
                    let had = kept.remove(&id);
                    format!("{id}: {}", if had { "as the app ships it again" } else { "as the app ships it" })
                }
                false => format!("{id}: {}", if kept.keep(Record { id: id.clone(), values }) { "changed" } else { "kept" }),
            }
        }
    };
    Ok(Plan { steps: vec![Step::document(&file, None, &kept)], said, ..Plan::default() })
}
