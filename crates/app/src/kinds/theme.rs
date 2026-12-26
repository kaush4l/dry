//! theme.rs: the kind `theme`. Its text is a line for each value, `dark color-accent: #112233`, which are set
//! over those it has; its pictures are files beside it, kept while a value names them.

use std::collections::BTreeMap;

use base64::Engine;
use dry_core::{Change, Document, MOST_PICTURE_BYTES, PictureName, Preferences, Theme, plain, readable};
use serde_json::{Value, json};

use super::{Plan, Step, Thing, Want};
use crate::store::Store;
use crate::{background, state};

pub fn ships() -> Vec<String> {
    Theme::built_in().into_iter().map(|theme| theme.name).collect()
}

pub fn theirs(store: &dyn Store) -> Vec<String> {
    let ships = ships();
    let is_theirs = |name: &String| !ships.contains(name) || over_a_shipped_one(store, name).is_some();
    state::read_themes(store).0.themes.into_iter().map(|theme| theme.name).filter(is_theirs).collect()
}

pub fn list(store: &dyn Store) -> Result<Vec<(String, String)>, String> {
    Ok(state::read_themes(store).0.themes.iter().map(|theme| (theme.name.clone(), String::new())).collect())
}

pub fn read(store: &dyn Store, name: &str) -> Result<Thing, String> {
    let (theme, _, files) = found(store, name)?;
    let note = format!("({name} has every value as the app ships it. app.read(theme, Terminal) shows the lines of a theme with values of its own.)");
    Ok(Thing { text: lines_of(&theme), files, note, ..Thing::default() })
}

/// The person's own in the folder of a theme the app ships, which stands in its place, and that folder.
fn over_a_shipped_one(store: &dyn Store, name: &str) -> Option<(String, Theme, Option<String>)> {
    let shipped = ships().into_iter().find(|shipped| plain(shipped) == plain(name))?;
    let (mut theme, format) = state::read_theme(store, &plain(name))?;
    theme.name = shipped;
    Some((plain(name), theme, format))
}

/// A theme, the format its file has, and its pictures.
type Found = (Theme, Option<String>, Vec<(String, Vec<u8>)>);

fn found(store: &dyn Store, name: &str) -> Result<Found, String> {
    let wanted = plain(name);
    let theirs = over_a_shipped_one(store, name);
    if theirs.is_none() && let Some((at, shipped)) = Theme::built_in().into_iter().enumerate().find(|(_, shipped)| plain(&shipped.name) == wanted) {
        // The default theme is built, not a file: no format, no pictures.
        if at == 0 {
            return Ok((shipped, None, Vec::new()));
        }
        // The format is the extension of the file the theme ships as.
        let file = dry_core::SHIPPED.iter().find(|entry| plain(entry.name) == wanted).and_then(|entry| entry.file_name.rsplit_once('.'));
        let pictures = dry_core::shipped_pictures(&shipped.name).iter().map(|&(file, bytes)| (file.to_string(), bytes.to_vec())).collect();
        return Ok((shipped, file.map(|(_, extension)| extension.to_string()), pictures));
    }
    let (folder, kept, format) = match theirs {
        Some(theirs) => theirs,
        None => {
            let folder = folder_for(name)?;
            let (kept, format) = state::read_theme(store, &folder).ok_or_else(|| format!("{name}: no theme by that name"))?;
            (folder, kept, format)
        }
    };
    let kept = state::changeable(kept)?;
    let (named, within) = (kept.pictures(), format!("{}/{folder}", state::THEMES));
    let mut pictures = Vec::new();
    for (file, _) in pictures_in(store, &within).into_iter().filter(|(_, picture)| named.contains(picture)) {
        pictures.extend(store.read_bytes(&format!("{within}/{file}"))?.map(|bytes| (file, bytes)));
    }
    Ok((kept, format, pictures))
}

/// Every value it sets: the variation, the token, the value.
fn values(theme: &Theme) -> Vec<(String, String, String)> {
    let values = values_of(theme);
    let sections = values.as_object().into_iter().flatten();
    let one = |(variation, set): (&String, &Value)| set.as_object().into_iter().flatten().map(|(token, value)| (variation.clone(), token.clone(), value.as_str().unwrap_or_default().to_string())).collect::<Vec<_>>();
    sections.flat_map(one).collect()
}

fn lines_of(theme: &Theme) -> String {
    values(theme).iter().map(|(variation, token, value)| format!("{variation} {token}: {value}")).collect::<Vec<_>>().join("\n")
}

/// The whole theme as `save_theme` takes it: its name, its format, its values, its pictures in base64.
pub fn whole(store: &dyn Store, name: &str) -> Result<Value, String> {
    let (theme, format, files) = found(store, name)?;
    let pictures: BTreeMap<String, String> = files.into_iter().map(|(file, bytes)| (file, base64::engine::general_purpose::STANDARD.encode(bytes))).collect();
    let values: Vec<Value> = values(&theme).into_iter().map(|(variation, token, value)| json!({ "variation": variation, "token": token, "value": value })).collect();
    let mut shared = json!({ "name": theme.name, "values": values, "pictures": pictures });
    // Left out when the theme is not kept in a file.
    if let Some(format) = format {
        shared["format"] = json!(format);
    }
    Ok(shared)
}

/// The values `save_theme` is given, a list or one on its own, as lines.
pub fn lines(values: &Value) -> Result<String, String> {
    let given: Vec<&Value> = match values {
        Value::Null => Vec::new(),
        Value::Array(many) => many.iter().collect(),
        one => vec![one],
    };
    let text = |value: &Value, name: &str| value[name].as_str().map(dry_core::on_a_line).ok_or_else(|| format!("save_theme: a value has no `{name}`"));
    given.into_iter().map(|value| Ok(format!("{} {}: {}\n", text(value, "variation")?, text(value, "token")?, text(value, "value")?))).collect()
}

/// Every line's value put in; where any cannot be, each of those, with the number of its line if there are several.
fn set_lines(theme: &mut Theme, text: &str) -> Result<(), Vec<String>> {
    let read = |line: &str| {
        let pair = super::plain::pairs(line)?.pop();
        pair.map(|(name, value)| {
            let (variation, token) = name.split_once(' ').ok_or_else(|| format!("{name}: write the variation, then the token: dark color-accent: #112233"))?;
            Ok(Change { variation: variation.to_string(), token: token.trim().to_string(), value })
        }).transpose()
    };
    let (mut changes, mut problems) = (Vec::new(), Vec::new());
    for (at, line) in text.lines().enumerate() {
        match read(line) {
            Ok(change) => changes.extend(change.map(|change| (at + 1, change))),
            Err(why) => problems.push((at + 1, why)),
        }
    }
    // (Together, so that a variation's `from` counts for each of its lines, wherever it stands. Each problem
    // begins with what it is about: `[dark] color-accent = "green"`, `[dark] color-glow`, or `dusk`.)
    let every: Vec<Change> = changes.iter().map(|(_, change)| change.clone()).collect();
    for why in set(theme, &every).err().into_iter().flatten() {
        let is_about = |Change { variation, token, value }: &Change| [format!("[{variation}] {token} = \"{value}\""), format!("[{variation}] {token}:"), format!("{variation}:")].iter().any(|begins| why.starts_with(begins));
        let line = changes.iter().find(|(line, change)| is_about(change) && !problems.iter().any(|(known, _)| known == line)).map_or(0, |(line, _)| *line);
        problems.push((line, why));
    }
    problems.sort_by_key(|(line, _)| *line);
    let is_one = text.lines().count() < 2;
    let said = |(line, why): (usize, String)| if line == 0 || is_one { why } else { format!("line {line}: {why}") };
    if problems.is_empty() { Ok(()) } else { Err(problems.into_iter().map(said).collect()) }
}

pub fn used_by(store: &dyn Store, name: &str) -> Vec<String> {
    // (The one that ships is there again.)
    if ships().iter().any(|shipped| plain(shipped) == plain(name)) {
        return Vec::new();
    }
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    let is_shown = preferences.look.theme.as_ref().is_some_and(|shown| plain(shown) == plain(name));
    preferences.look.theme.filter(|_| is_shown).map(|shown| format!("{shown}: the theme shown now; show another first, then remove it")).into_iter().collect()
}

pub fn plan(store: &dyn Store, name: &str, want: &Want) -> Result<Plan, String> {
    match want {
        Want::Gone => removed(store, name),
        Want::Text { text, files, format } => saved(store, name, format.as_deref(), files, |theme| set_lines(theme, text)),
        Want::Value { key, value } => {
            let (variation, token) = key.split_once('.').ok_or_else(|| format!("{key}: write the variation, then the token: dark.color-accent"))?;
            if state::read_theme(store, &folder_for(name)?).is_none() {
                return Err(format!("{name}: no theme by that name"));
            }
            saved(store, name, None, &BTreeMap::new(), |theme| match value {
                Some(value) => set(theme, &[Change::new(variation, token, value.trim())]),
                None => without(theme, variation, token),
            })
        }
    }
}

/// The values put in, each font among them one that is installed here.
fn set(theme: &mut Theme, changes: &[Change]) -> Result<(), Vec<String>> {
    let named: Vec<&Change> = changes.iter().filter(|change| change.token.starts_with("font-family") && change.value != "same").collect();
    let fonts = if named.is_empty() { Vec::new() } else { crate::fonts::installed() };
    let missing = named.iter().filter(|change| !fonts.contains(&change.value));
    let mut problems: Vec<String> = missing.map(|change| format!("[{}] {} = \"{}\": no font by that name here", change.variation, change.token, change.value)).collect();
    problems.extend(theme.set_values(changes).err().into_iter().flatten());
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// Its own value taken away, so what it starts from shows again.
fn without(theme: &mut Theme, variation: &str, token: &str) -> Result<(), Vec<String>> {
    let mut tree = theme.to_tree();
    if tree.get_mut(variation).and_then(Value::as_object_mut).and_then(|values| values.remove(token)).is_none() {
        return Err(vec![format!("[{variation}] {token}: {} has no value of its own there", theme.name)]);
    }
    let changed = Theme::from_tree(tree);
    if !changed.notes.is_empty() {
        return Err(changed.notes);
    }
    *theme = changed;
    Ok(())
}

fn saved(store: &dyn Store, name: &str, format: Option<&str>, files: &BTreeMap<String, String>, change: impl FnOnce(&mut Theme) -> Result<(), Vec<String>>) -> Result<Plan, String> {
    let folder = folder_for(name)?;
    // An unknown format is refused whatever keeps state, before anything is kept.
    if let Some(format) = format {
        readable(&format!("{}.{format}", state::THEME))?;
    }
    let (mut theme, kept_format, made) = match state::read_theme(store, &folder) {
        Some((kept, kept_format)) => (state::changeable(kept)?, kept_format, false),
        None => (Theme::new(name), None, true),
    };
    if let (Some(given), Some(kept)) = (format, &kept_format)
        && given != kept
    {
        return Err(format!("{name}: kept as {kept}; a theme's format is set when it is made"));
    }

    // Every problem is collected, so one refusal says them all.
    let mut problems = Vec::new();
    let values_set = match change(&mut theme) {
        Ok(()) => true,
        Err(found) => {
            problems.extend(found);
            false
        }
    };
    // Each picture given: (its file name, its name, its bytes when good).
    let mut given: Vec<(String, PictureName, Option<Vec<u8>>)> = Vec::new();
    for (file, text) in files {
        let picture = match PictureName::from_file(file) {
            Ok(picture) => picture,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        if given.iter().any(|(_, other, _)| *other == picture) {
            problems.push(format!("{file}: the same picture as another file given"));
        }
        let bytes = match picture_bytes(file, text) {
            Ok(bytes) => Some(bytes),
            Err(problem) => {
                problems.push(problem);
                None
            }
        };
        given.push((file.clone(), picture, bytes));
    }
    let folder_name = format!("{}/{folder}", state::THEMES);
    let in_folder = pictures_in(store, &folder_name);
    // With the values refused, what the theme names is not known: no more to say.
    let named = theme.pictures();
    if values_set {
        for (file, picture, _) in &given {
            if !named.contains(picture) {
                problems.push(format!("{file}: no value in the theme names this picture"));
            }
        }
        for picture in &named {
            if !given.iter().any(|(_, other, _)| other == picture) && !in_folder.iter().any(|(_, other)| other == picture) {
                problems.push(format!("{picture}: named by a value, but not in the theme's folder"));
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }

    // The pictures first, then the values that name them, then what is
    // no longer named: a failure part-way never leaves values naming a
    // picture that is gone.
    let mut steps: Vec<Step> = given.iter().map(|(file, _, bytes)| Step::Write(format!("{folder_name}/{file}"), bytes.clone().unwrap_or_default())).collect();
    steps.push(Step::document(&state::theme_name(&folder), format, &theme));
    for (file, picture) in &in_folder {
        let replaced = given.iter().any(|(given_file, other, _)| other == picture && given_file != file);
        if !named.contains(picture) || replaced {
            steps.push(Step::Remove(format!("{folder_name}/{file}")));
        }
    }
    // A kept theme keeps its own name: preferences find a theme by its exact name.
    Ok(Plan { steps, said: format!("{}: {}", theme.name, if made { "made" } else { "saved" }), ..Plan::default() })
}

fn removed(store: &dyn Store, name: &str) -> Result<Plan, String> {
    let is_shipped = Theme::built_in().iter().any(|shipped| plain(&shipped.name) == plain(name));
    let (folder, said) = match over_a_shipped_one(store, name) {
        Some((folder, theme, _)) => (folder, format!("{}: as the app ships it again", theme.name)),
        None if is_shipped => return Err(format!("{name}: a theme the app ships; it stays")),
        None => {
            let folder = folder_for(name)?;
            let Some((kept, _)) = state::read_theme(store, &folder) else {
                return Err(format!("{name}: no theme by that name"));
            };
            (folder, format!("{}: removed", kept.name))
        }
    };
    // The values first: a failure part-way leaves pictures no theme
    // names, never a theme that names a picture that is gone.
    let within = format!("{}/{folder}", state::THEMES);
    let pictures = store.files(&within).into_iter().map(|file| Step::Remove(format!("{within}/{file}")));
    Ok(Plan { steps: std::iter::once(Step::RemoveDocument(state::theme_name(&folder))).chain(pictures).collect(), said, ..Plan::default() })
}

/// The folder a theme's name gives: its letters a-z and digits in lower
/// case, one `-` for each run of anything else ("Deep Ocean" → `deep-ocean`).
/// So no name can point outside `themes`. The name of a theme the app ships
/// is refused: a theme is saved under its own name only.
pub fn folder_for(name: &str) -> Result<String, String> {
    let folder = plain(name);
    if folder.is_empty() {
        return Err(format!("{name:?}: a theme name needs a letter a-z or a digit"));
    }
    if Theme::built_in().iter().any(|theme| plain(&theme.name) == folder) {
        return Err(format!("{name}: a theme the app ships; save it under another name"));
    }
    Ok(folder)
}

/// What `save_theme` takes to make the person's own copy of a theme the app
/// ships, "My Cat" of "Cat"; of one copied before, only its name. One of
/// that name that they changed since, or that holds a picture of their own,
/// stays as it is: the copy is then "My Cat 2".
pub fn copy_of_mine(store: &dyn Store, shipped: &Theme) -> Result<Value, String> {
    for number in 1.. {
        let name = if number == 1 { format!("My {}", shipped.name) } else { format!("My {} {number}", shipped.name) };
        let folder = folder_for(&name)?;
        match state::read_theme(store, &folder) {
            Some((kept, _)) if is_but_a_wallpaper_away(&kept, shipped) => return Ok(serde_json::json!({ "name": kept.name })),
            Some(_) => {}
            // (A theme that is there and cannot be read is not written over.)
            None if store.names(state::THEMES).contains(&folder) => {}
            None => {
                let mut copy = whole(store, &shipped.name)?;
                copy["name"] = name.into();
                return Ok(copy);
            }
        }
    }
    unreachable!("a number is always free")
}

/// Whether `kept` is `shipped` with another wallpaper, and one that can be
/// had back: the app draws it.
fn is_but_a_wallpaper_away(kept: &Theme, shipped: &Theme) -> bool {
    let without = |theme: &Theme| {
        let mut values = values_of(theme);
        for section in values.as_object_mut().into_iter().flat_map(|sections| sections.values_mut()).filter_map(Value::as_object_mut) {
            section.remove(crate::wallpaper::TOKEN);
        }
        values
    };
    let is_the_apps = |picture: &PictureName| shipped.pictures().contains(picture) || crate::wallpaper::is_drawn_here(picture.as_str());
    without(kept) == without(shipped) && kept.pictures().iter().all(is_the_apps)
}

/// One picture's bytes from its base64 text, or the problem with it, a line
/// that starts with its file name: not base64, over 1 MB, or not a picture
/// this app can draw (background.rs says which).
fn picture_bytes(file: &str, text: &str) -> Result<Vec<u8>, String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(text).map_err(|error| format!("{file}: not base64 ({error})"))?;
    if bytes.len() as u64 > MOST_PICTURE_BYTES {
        return Err(format!("{file}: {} bytes; a picture is at most 1 MB", bytes.len()));
    }
    background::check(&bytes).map_err(|problem| format!("{file}: {problem}"))?;
    Ok(bytes)
}

/// A theme's tree without its name: its values, a section for each variation.
pub fn values_of(theme: &Theme) -> Value {
    let mut tree = theme.to_tree();
    if let Some(object) = tree.as_object_mut() {
        object.remove("name");
    }
    tree
}

/// The pictures in a theme's folder: each file's name and its picture's
/// name, in file name order. A file that is no picture (a store may list a
/// leftover) is not one.
fn pictures_in(store: &dyn Store, folder: &str) -> Vec<(String, PictureName)> {
    store.files(folder).into_iter().filter_map(|file| PictureName::from_file(&file).ok().map(|picture| (file, picture))).collect()
}
