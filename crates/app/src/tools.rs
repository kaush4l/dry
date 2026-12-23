//! The tools: what an agent may do to themes, the preferences, the page and
//! the records it shows, the instances, and this app's server and
//! connection. Each is described the way the MCP standard describes a tool, a name, a
//! description and a JSON Schema of its arguments, and called the same way:
//! a name and JSON arguments in, text out, or a refusal. An MCP server later carries `list` and `call`
//! over its wire; nothing here changes for it.
//!
//! A tool is written once, as a function inside `tool!`: the function's
//! name is the tool's name, its `///` doc the description, and its
//! parameters after `store` the arguments, each with its own `///` doc. The
//! macro turns that into what MCP needs, at build time, and adds the tool
//! to the one list `list` and `call` read. Nothing else names a tool.
//!
//! `store` is where the app keeps its state (state.rs, store/): the themes
//! made, the preferences and the page, as files or in a database. A theme
//! is named, never given a folder, and no argument names a path.
//!
//! A tool that steers instances also takes `instances: &dyn Steered`, after
//! the store: the instances the pages show, kept here or a far server's
//! (instances/steered.rs). It never asks which; `call_on` is given the one
//! shown, and `call` the ones kept in the store.

use std::collections::BTreeMap;

use base64::Engine;
use dry_core::pet::{self, Pet};
use dry_core::ui::{Data, File, Given, Route, Ui};
use dry_core::{Change, Document, MOST_PICTURE_BYTES, Page, Placed, PictureName, Preferences, Record, Records, Region, Theme, plain, readable};
use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::describe::{self, Description};
use crate::store::Store;
use crate::instances::kept::Kept;
use crate::instances::steered::Steered;
use crate::{background, components, fonts, live, network, state};
use dry_core::instances::Action;

/// Every tool, described, in name order. The desktop's `--tools`: a page
/// gets one function, `dry.call`.
#[cfg(not(target_family = "wasm"))]
pub fn list() -> Vec<Description> {
    let mut tools: Vec<Description> =
        inventory::iter::<Entry>.into_iter().map(|entry| describe::describe(entry.name, (entry.schema)())).collect();
    tools.sort_by_key(|tool| tool.name);
    tools
}

/// Call a tool by its name with its JSON arguments (MCP `tools/call`), on
/// the state kept in `store`. A name `page/route` calls a route a page
/// names in `## api`: the tool it names, with what it fixes and the rest
/// given here.
///
/// The instances steered are those kept in `store`: for a `--call`, a
/// browser's `dry.call`, and the tests. The window uses `call_on`.
pub fn call(store: &dyn Store, name: &str, arguments: Value) -> Result<String, String> {
    call_on(store, &Kept::new(store), name, arguments)
}

/// As `call`, steering `instances`: the ones the window shows.
pub fn call_on(store: &dyn Store, instances: &dyn Steered, name: &str, arguments: Value) -> Result<String, String> {
    let reach = Reach { store, instances };
    match name.rsplit_once('/') {
        Some((page, route)) => {
            let route = routed(&state::ui(store, &mut Vec::new()), page, route)?;
            let arguments = joined(&route, arguments).map_err(|problem| format!("{name}: {problem}"))?;
            run(&reach, &route.call.tool, arguments)
        }
        None => run(&reach, name, arguments),
    }
}

/// What a tool works on: the store, and the instances the pages show.
pub struct Reach<'a> {
    pub store: &'a dyn Store,
    pub instances: &'a dyn Steered,
}

/// Call one of the app's own tools.
fn run(reach: &Reach, name: &str, arguments: Value) -> Result<String, String> {
    match entry(name) {
        Some(entry) => (entry.run)(reach, arguments),
        None => Err(format!("{name}: no tool by that name")),
    }
}

fn entry(name: &str) -> Option<&'static Entry> {
    inventory::iter::<Entry>.into_iter().find(|entry| entry.name == name)
}

/// The names of what a tool takes.
fn takes(entry: &Entry) -> Vec<String> {
    let schema = (entry.schema)();
    let properties = schema.as_object().and_then(|schema| schema.get("properties")).and_then(Value::as_object);
    properties.map(|properties| properties.keys().cloned().collect()).unwrap_or_default()
}

/// What every tool takes, for whoever checks a call before it is made (a
/// keys file, `keys.rs`): its name, every argument's name, and those it
/// cannot be called without. From the same schema `list` describes it by.
pub fn shapes() -> Vec<dry_core::ui::keys::Tool> {
    let shape = |entry: &'static Entry| {
        let schema = (entry.schema)();
        let needs = schema.as_object().and_then(|schema| schema.get("required")).and_then(Value::as_array);
        let needs = needs.map(|needs| needs.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
        dry_core::ui::keys::Tool { name: entry.name.to_string(), takes: takes(entry), needs }
    };
    inventory::iter::<Entry>.into_iter().map(shape).collect()
}

/// A name as the app calls it: `add_note` for `add-note`.
fn rust(name: &str) -> String {
    name.replace('-', "_")
}

/// The route `route` of the page `page` of `ui`.
fn routed(ui: &Ui, page: &str, route: &str) -> Result<Route, String> {
    let page = ui.pages().iter().find(|one| rust(&one.name) == rust(page)).ok_or_else(|| format!("{page}: not a page this app has"))?;
    page.routes().iter().find(|one| *one.name == rust(route)).cloned().ok_or_else(|| {
        let names: Vec<&str> = page.routes().iter().map(|one| &*one.name).collect();
        format!("{}/{route}: not a route {} names ({})", page.name, page.name, names.join(", "))
    })
}

/// What the route fixes, with `given` beside it: what it fixes cannot be
/// given again.
fn joined(route: &Route, given: Value) -> Result<Value, String> {
    let mut given = match given {
        Value::Null => serde_json::Map::new(),
        Value::Object(given) => given,
        _ => return Err("what it is given is an object of named values".to_string()),
    };
    for (name, value) in route.call.with.iter() {
        if given.contains_key(&**name) {
            return Err(format!("`{name}` is fixed by the route"));
        }
        given.insert(name.to_string(), fixed(value));
    }
    Ok(Value::Object(given))
}

/// What a route fixes, as JSON: words, or values of their own.
fn fixed(given: &Given) -> Value {
    match given {
        Given::Words(words) | Given::Typed(words) => Value::from(&**words),
        Given::Lines(lines) => lines.iter().map(|(name, given)| (name.to_string(), fixed(given))).collect::<serde_json::Map<_, _>>().into(),
    }
}

/// What is wrong with the calls in `ui` as the app runs them: each route
/// names a tool and fixes only what it takes, and each call reaches a tool
/// or a route there is, giving nothing a route fixes. One line each, the
/// file first.
fn call_problems(ui: &Ui) -> Vec<String> {
    let mut problems = Vec::new();
    for page in ui.pages() {
        for route in page.routes() {
            let at = format!("pages/{}.md: api {}", page.name, route.name);
            let Some(entry) = entry(&route.call.tool) else {
                problems.push(format!("{at}: {}: no tool by that name", route.call.tool));
                continue;
            };
            let takes = takes(entry);
            for (name, _) in route.call.with.iter().filter(|(name, _)| !takes.contains(&name.to_string())) {
                problems.push(format!("{at}: {} takes no `{name}` ({})", entry.name, takes.join(", ")));
            }
        }
    }
    for (file, call) in ui.calls() {
        match call.tool.rsplit_once('/') {
            None if entry(&call.tool).is_none() => problems.push(format!("{file}: a call to {}: no tool by that name", call.tool)),
            None => {}
            Some((page, name)) => match routed(ui, page, name) {
                Err(problem) => problems.push(format!("{file}: a call to {problem}")),
                Ok(route) => {
                    for (given, _) in call.with.iter().filter(|(given, _)| route.call.with.iter().any(|(fixed, _)| fixed == given)) {
                        problems.push(format!("{file}: a call to {}: `{given}` is fixed by the route", call.tool));
                    }
                }
            },
        }
    }
    problems
}

/// What a change to a pet's file does, line by line: the first few that
/// come or go. (A page's says it in the page's own terms.)
fn line_changes(old: &str, new: &str) -> Vec<String> {
    const SHOWN: usize = 12;
    let only_in = |one: &str, other: &str, sign: &str| {
        let others: Vec<&str> = other.lines().collect();
        one.lines().filter(|line| !line.trim().is_empty() && !others.contains(line)).map(|line| format!("{sign} {}", line.trim())).collect::<Vec<_>>()
    };
    let mut changes = [only_in(old, new, "no longer:"), only_in(new, old, "now:")].concat();
    if changes.len() > SHOWN {
        let more = changes.split_off(SHOWN).len();
        changes.push(format!("and {more} more lines"));
    }
    changes
}

/// The folder `kind` is saved in: a page's, a component's, an object's or a pet's.
fn folder_of(kind: &str) -> Result<&'static str, String> {
    let kinds = state::SAVED.iter().find(|(_, one)| *one == kind).map(|(folder, _)| *folder);
    kinds.ok_or_else(|| format!("{kind}: not a kind of the UI (object, component, page, pet)"))
}

/// What the app shows with `text` as the file `folder`/`name`, beside the
/// rest of what is saved, and what it breaks elsewhere; refused when the
/// file itself has a mistake. With no text, without that file.
fn with_file(store: &dyn Store, folder: &str, name: &str, text: &str) -> Result<(Ui, Vec<String>), String> {
    // A pet is no part of a page: only its own file can be wrong.
    if folder == state::PETS {
        pet::check_name(name)?;
        if !text.trim().is_empty() {
            Pet::read(&format!("{folder}/{name}.md"), text).map_err(|problems| problems.join("\n"))?;
        }
        return Ok((state::ui(store, &mut Vec::new()), Vec::new()));
    }
    let mut files = state::saved_files(store, &mut Vec::new());
    let problems = |files: &[File]| {
        let (ui, mut problems) = Ui::with(files);
        problems.extend(call_problems(&ui));
        (ui, problems)
    };
    let (_, before) = problems(&files);
    files.retain(|file| (file.folder.as_str(), file.name.as_str()) != (folder, name));
    if !text.trim().is_empty() {
        files.push(File { folder: folder.to_string(), name: name.to_string(), text: text.to_string() });
    }
    let (ui, after) = problems(&files);
    let (own, others): (Vec<String>, Vec<String>) = after.into_iter().partition(|problem| problem.starts_with(&format!("{folder}/{name}.md")));
    match own.is_empty() {
        true => Ok((ui, others.into_iter().filter(|problem| !before.contains(problem)).collect())),
        false => Err(own.join("\n")),
    }
}

/// One tool in the list. `tool!` makes one for each tool it is given.
struct Entry {
    name: &'static str,
    /// The JSON Schema of the tool's arguments, their docs included. Only
    /// `list` reads it, and a browser lists no tools; the field stays so a
    /// tool is written once for every target.
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    schema: fn() -> Schema,
    /// Read the arguments from JSON, then run the tool.
    run: fn(&Reach, Value) -> Result<String, String>,
}

// The one list of tools (Java: a ServiceLoader, filled by the compiler
// instead of by a file). Each `inventory::submit!` below adds its entry as
// the program starts, before `main` runs.
inventory::collect!(Entry);

/// Write a tool once, as a function, and it describes and registers itself.
/// From the function, the macro writes:
///
/// - a struct named after it holding its arguments, with their `///` docs,
///   which serde reads from JSON and schemars describes (both with code
///   they write at build time);
/// - `run`: read that struct from JSON, take the arguments out of it, then
///   the function's body;
/// - the tool's `Entry`, added to the list.
///
/// Every tool takes `store: &dyn Store` first and returns `Result<String, String>`;
/// one that steers instances takes `instances: &dyn Steered` next. A
/// function shaped any other way does not compile.
// (Two shapes, so two rules; the first that fits is used. Both hand the
// function to the third, `@written`, which writes the code.)
macro_rules! tool {
    (
        $(#[$doc:meta])*
        fn $name:ident(
            $store:ident: &dyn Store,
            $instances:ident: &dyn Steered,
            $( $(#[$arg_doc:meta])* $arg:ident: $ty:ty ),* $(,)?
        ) -> Result<String, String> $body:block
    ) => {
        tool!(@written [$(#[$doc])*] $name, $store, $instances, [$( [$(#[$arg_doc])*] $arg: $ty ),*] $body);
    };
    (
        $(#[$doc:meta])*
        fn $name:ident(
            $store:ident: &dyn Store,
            $( $(#[$arg_doc:meta])* $arg:ident: $ty:ty ),* $(,)?
        ) -> Result<String, String> $body:block
    ) => {
        tool!(@written [$(#[$doc])*] $name, $store, _instances, [$( [$(#[$arg_doc])*] $arg: $ty ),*] $body);
    };
    (@written [$(#[$doc:meta])*] $name:ident, $store:ident, $instances:ident, [$( [$(#[$arg_doc:meta])*] $arg:ident: $ty:ty ),*] $body:block) => {
        $(#[$doc])*
        #[derive(Deserialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        #[allow(non_camel_case_types)]
        struct $name {
            $( $(#[$arg_doc])* $arg: $ty, )*
        }

        impl $name {
            fn run(reach: &Reach, arguments: Value) -> Result<String, String> {
                // (`allow`: a tool that steers instances may not need the store.)
                #[allow(unused_variables)]
                let $store = reach.store;
                let $instances = reach.instances;
                // A wrong argument is refused here, before the tool runs.
                let $name { $($arg),* } =
                    describe::read_json(arguments).map_err(|e| format!("{}: {e}", stringify!($name)))?;
                $body
            }
        }

        inventory::submit! {
            Entry { name: stringify!($name), schema: describe::schema::<$name>, run: $name::run }
        }
    };
}

tool! {
    /// Make a theme, or change a kept one, with its pictures, all of it or
    /// none: if any one thing cannot be saved, nothing is, and every problem
    /// is listed. The values given are set over the theme's own. The theme
    /// keeps the pictures its values name and no other.
    fn save_theme(
        store: &dyn Store,
        /// The theme's name as people see it, e.g. "Deep Ocean". Two names
        /// are the same theme when their letters a-z and digits are the same.
        /// A theme the app ships cannot be saved under its name.
        name: String,
        /// The format a new theme is kept in when state is kept in files:
        /// "md" (the default) or "toml". A kept theme stays in its own.
        format: Option<String>,
        /// The values to set. Left out, none change.
        #[serde(default, deserialize_with = "one_or_many")]
        values: Option<Vec<TokenValue>>,
        /// The pictures to keep, by file name (a name of lower-case letters,
        /// digits and dashes, then .jpg, .jpeg or .png), each file's bytes
        /// in base64, at most 1 MB. A value names a picture without its
        /// extension; each picture given must be named by a value.
        pictures: Option<BTreeMap<String, String>>,
    ) -> Result<String, String> {
        let folder = folder_for(&name)?;
        // An unknown format is refused whatever keeps state, before anything is kept.
        if let Some(format) = &format {
            readable(&format!("{}.{format}", state::THEME))?;
        }
        let (mut theme, kept_format, made) = match state::read_theme(store, &folder) {
            Some((kept, kept_format)) => (state::changeable(kept)?, kept_format, false),
            None => (Theme::new(&name), None, true),
        };
        if let (Some(given), Some(kept)) = (&format, &kept_format)
            && given != kept
        {
            return Err(format!("{name}: kept as {kept}; a theme's format is set when it is made"));
        }

        // Every problem is collected, so one refusal says them all.
        let mut problems = Vec::new();
        let changes: Vec<Change> = values
            .unwrap_or_default()
            .into_iter()
            .map(|value| Change { variation: value.variation, token: value.token, value: value.value })
            .collect();
        let values_set = match theme.set_values(&changes) {
            Ok(()) => true,
            Err(found) => {
                problems.extend(found);
                false
            }
        };
        // Each picture given: (its file name, its name, its bytes when good).
        let mut given: Vec<(String, PictureName, Option<Vec<u8>>)> = Vec::new();
        for (file, text) in pictures.unwrap_or_default() {
            let picture = match PictureName::from_file(&file) {
                Ok(picture) => picture,
                Err(problem) => {
                    problems.push(problem);
                    continue;
                }
            };
            if given.iter().any(|(_, other, _)| *other == picture) {
                problems.push(format!("{file}: the same picture as another file given"));
            }
            let bytes = match picture_bytes(&file, &text) {
                Ok(bytes) => Some(bytes),
                Err(problem) => {
                    problems.push(problem);
                    None
                }
            };
            given.push((file, picture, bytes));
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
        for (file, _, bytes) in &given {
            store.write_bytes(&format!("{folder_name}/{file}"), bytes.as_deref().unwrap_or_default())?;
        }
        state::write(store, &state::theme_name(&folder), format.as_deref(), &theme)?;
        for (file, picture) in &in_folder {
            let replaced = given.iter().any(|(given_file, other, _)| other == picture && given_file != file);
            if !named.contains(picture) || replaced {
                store.remove_bytes(&format!("{folder_name}/{file}"))?;
            }
        }
        // A kept theme keeps its own name: preferences find a theme by its exact name.
        Ok(format!("{}: {}", theme.name, if made { "made" } else { "saved" }))
    }
}

tool! {
    /// Take away a theme made here, with its pictures. One the app ships
    /// stays, and so does the one shown now: show another first.
    fn remove_theme(
        store: &dyn Store,
        /// The theme's name, as given to save_theme.
        theme: String,
    ) -> Result<String, String> {
        if Theme::built_in().iter().any(|shipped| plain(&shipped.name) == plain(&theme)) {
            return Err(format!("{theme}: a theme the app ships; it stays"));
        }
        let folder = folder_for(&theme)?;
        let Some((kept, _)) = state::read_theme(store, &folder) else {
            return Err(format!("{theme}: no theme by that name"));
        };
        let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
        if preferences.look.theme.is_some_and(|shown| plain(&shown) == plain(&kept.name)) {
            return Err(format!("{}: the theme shown now; show another first, then remove it", kept.name));
        }
        // The values first: a failure part-way leaves pictures no theme
        // names, never a theme that names a picture that is gone.
        store.remove(&state::theme_name(&folder))?;
        for file in store.files(&format!("{}/{folder}", state::THEMES)) {
            store.remove_bytes(&format!("{}/{folder}/{file}", state::THEMES))?;
        }
        Ok(format!("{}: removed", kept.name))
    }
}

// An argument's type, not a tool, so a plain struct. Its `///` docs, like a
// tool's, are what a model reads. A share holds the same values.
/// One value of one token in one variation.
#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct TokenValue {
    /// The variation, e.g. "dark": "light", "dark", or one of the theme's
    /// own, e.g. "midnight".
    variation: String,
    /// The token, e.g. "color-accent" or "radius-md"; or "from", with the
    /// value "light" or "dark", to make a variation of the theme's own that
    /// starts from that one.
    token: String,
    /// The value, of the token's kind: a colour "#RRGGBB", or "#RRGGBBAA"
    /// with alpha; a size, a number 0 or more; or a picture's name, or
    /// "none".
    value: String,
}

/// A list of values, or one on its own: a page's press sends one value as
/// an object (`- values` with its lines inside), a model a list. The schema
/// says a list, so a model is told one way.
fn one_or_many<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<TokenValue>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        Many(Vec<TokenValue>),
        One(TokenValue),
    }
    Ok(Option::<OneOrMany>::deserialize(deserializer)?.map(|given| match given {
        OneOrMany::Many(values) => values,
        OneOrMany::One(value) => vec![value],
    }))
}

/// A theme's whole folder as one JSON value: what `save_theme` takes back.
#[derive(Serialize)]
struct Share {
    name: String,
    /// Left out when the theme is not kept in a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    values: Vec<TokenValue>,
    /// Each picture's file name, and its bytes in base64.
    pictures: BTreeMap<String, String>,
}

tool! {
    /// The whole theme as one JSON value: its name, its format, the values
    /// it sets, and its pictures in base64. Give it to save_theme, under
    /// another name, to copy the theme or send it to someone else.
    fn share_theme(
        store: &dyn Store,
        /// The theme's name, as given to save_theme, or one the app ships.
        theme: String,
    ) -> Result<String, String> {
        let wanted = plain(&theme);
        let shipped = Theme::built_in().into_iter().enumerate().find(|(_, shipped)| plain(&shipped.name) == wanted);
        let (stored, format, pictures) = match shipped {
            // The default theme is built, not a file: no format, no pictures.
            Some((0, shipped)) => (shipped, None, BTreeMap::new()),
            Some((_, shipped)) => {
                // The format is the extension of the file the theme ships as.
                let format = dry_core::SHIPPED
                    .iter()
                    .find(|entry| plain(entry.name) == wanted)
                    .and_then(|entry| entry.file_name.rsplit_once('.'))
                    .map(|(_, extension)| extension.to_string());
                let pictures = dry_core::shipped_pictures(&shipped.name)
                    .iter()
                    .map(|&(file, bytes)| (file.to_string(), base64::engine::general_purpose::STANDARD.encode(bytes)))
                    .collect();
                (shipped, format, pictures)
            }
            None => {
                let folder = folder_for(&theme)?;
                let Some((kept, format)) = state::read_theme(store, &folder) else {
                    return Err(format!("{theme}: no theme by that name"));
                };
                let kept = state::changeable(kept)?;
                let named = kept.pictures();
                let mut pictures = BTreeMap::new();
                for (file, picture) in pictures_in(store, &format!("{}/{folder}", state::THEMES)) {
                    if !named.contains(&picture) {
                        continue;
                    }
                    if let Some(bytes) = store.read_bytes(&format!("{}/{folder}/{file}", state::THEMES))? {
                        pictures.insert(file, base64::engine::general_purpose::STANDARD.encode(bytes));
                    }
                }
                (kept, format, pictures)
            }
        };
        let mut values = Vec::new();
        for (variation, set) in values_of(&stored).as_object().into_iter().flatten() {
            for (token, value) in set.as_object().into_iter().flatten() {
                values.push(TokenValue {
                    variation: variation.clone(),
                    token: token.clone(),
                    value: value.as_str().unwrap_or_default().to_string(),
                });
            }
        }
        let share = Share { name: stored.name, format, values, pictures };
        serde_json::to_string_pretty(&share).map_err(|e| e.to_string())
    }
}

tool! {
    /// Give the app a wallpaper: the picture behind everything, on every
    /// page. A theme names its picture, so it is kept in the theme shown
    /// when that is one of the person's own; when the app ships that one, a
    /// copy of it is made, "My Default", and shown ("My Default 2" when one
    /// by that name looks otherwise). Everything else about the look stays
    /// as it is.
    fn set_wallpaper(
        store: &dyn Store,
        /// One the app draws in the theme's own colours, light by day and
        /// dark by night: "dawn", "hills", "aurora" or "dots"; or a drawing
        /// written out, "<svg viewBox='0 0 160 100'>...</svg>", which covers
        /// the window; or a JPEG or PNG as "data:image/jpeg;base64,..."; or
        /// "none", for no wallpaper.
        picture: String,
    ) -> Result<String, String> {
        let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
        let (look, _) = state::read_themes(store).0.with_preferences(&preferences, &fonts::installed());
        let shown = look.current();
        let mut saved = match folder_for(&shown.name) {
            Ok(_) => serde_json::json!({ "name": shown.name }),
            Err(_) => copy_of_mine(store, shown)?,
        };
        let theme = saved["name"].as_str().unwrap_or_default().to_string();
        let (values, pictures) = crate::wallpaper::in_every_variation(&picture, shown)?;
        let mut all = saved["values"].as_array().cloned().unwrap_or_default();
        // The picture it had is named no more, so it goes with these.
        all.retain(|value| value["token"] != crate::wallpaper::TOKEN);
        all.extend(values);
        (saved["values"], saved["pictures"]) = (all.into(), pictures.into());
        call(store, "save_theme", saved)?;
        call(store, "set_preferences", serde_json::json!({ "theme": theme, "variation": look.variation_name() }))?;
        Ok(match picture.trim() {
            "none" => format!("{theme} is shown, with no wallpaper"),
            _ => format!("the wallpaper is in the theme {theme}, which is shown now"),
        })
    }
}

tool! {
    /// Pick the page, the pet, the theme, the variation and the font the app shows,
    /// now and at every start (but the page: the app opens on the dashboard
    /// at every start), and set values of the person's own on top of
    /// whichever theme is picked. Only what is given changes, and nothing
    /// changes if any of it cannot be shown. Give none to see what the app
    /// shows.
    fn set_preferences(
        store: &dyn Store,
        instances: &dyn Steered,
        /// A page's name, e.g. "dashboard", "home" or "gallery", or one
        /// given to save_ui.
        page: Option<String>,
        /// A pet's name: "cat", "journey", one given to save_ui, or "none".
        pet: Option<String>,
        /// What the pet reacts to: "all" its file has a hook for, "few" (the
        /// agent waits, answered or failed), or "none".
        reactions: Option<String>,
        /// A theme's name: one the app ships, e.g. "Default" or "Terminal",
        /// or one given to save_theme.
        theme: Option<String>,
        /// The variation, e.g. "dark": "light", "dark", or one of the
        /// theme's own.
        variation: Option<String>,
        /// A font's family name: one installed on this machine, or
        /// "Amarante", which the app carries.
        font: Option<String>,
        /// The language of the app's own words, by its name or code, e.g.
        /// "English" or "es".
        language: Option<String>,
        /// An instance's id, e.g. "helper-1": the one the instance page shows.
        instance: Option<String>,
        /// A session's id, e.g. "shell-1": the one the server page shows.
        /// One whose program has ended is started again, with its kind's
        /// `resume` when it has one.
        session: Option<String>,
        /// An engine's name, e.g. "helper" or "builder": the one the home
        /// page shows, with its runs. The newest of its runs is then the
        /// open one, or none when it has none. Left out while an instance
        /// is given, the home page shows that instance's engine.
        engine: Option<String>,
        /// The person's own values, shown on top of any theme: each a
        /// colour or a size, in "light" or "dark". An empty value takes the
        /// person's own away, so the theme's shows again.
        values: Option<Vec<TokenValue>>,
    ) -> Result<String, String> {
        // None kept yet: everything as built in.
        let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
        let changes = page.is_some() || pet.is_some() || reactions.is_some() || theme.is_some() || variation.is_some() || font.is_some() || language.is_some() || instance.is_some() || session.is_some() || engine.is_some() || values.is_some();
        for TokenValue { variation, token, value } in values.unwrap_or_default() {
            let base = dry_core::VARIATIONS.iter().position(|base| *base == variation).ok_or_else(|| format!("{variation}: your own values are kept in light or dark"))?;
            match value.trim() {
                "" => preferences.own_mut(base).remove(&token),
                value => preferences.own_mut(base).insert(token, value.to_string()),
            };
        }
        if let Some(name) = &page {
            state::ui(store, &mut Vec::new()).page(name)?;
        }
        if let Some(name) = &pet {
            state::pet(store, name)?;
        }
        if let Some(name) = &reactions {
            pet::Reactions::named(name)?;
        }
        if let Some(id) = &instance
            && instances.open(id).is_none()
        {
            return Err(format!("{id}: no instance by that id"));
        }
        if let Some(name) = &engine
            && !crate::board::engine_known(store, name)
        {
            let names: Vec<String> = crate::instances::engines().into_iter().map(|(name, _)| name).collect();
            return Err(format!("{name}: not an engine there is ({})", names.join(", ")));
        }
        // The home page shows one engine and its runs together: an
        // instance opened brings its engine, and an engine picked brings
        // the newest of its runs, or none.
        let engine_of = |id: &str| instances.open(id).map(|shown| shown.instance.engine);
        match (&engine, &instance) {
            (Some(name), None) => {
                let open = preferences.view.instance.as_deref().and_then(engine_of);
                if open.as_deref() != Some(name.as_str()) {
                    preferences.view.instance = instances.list().into_iter().rfind(|card| card.engine == *name).map(|card| card.id);
                }
            }
            (None, Some(id)) => preferences.view.engine = engine_of(id).or(preferences.view.engine.take()),
            _ => {}
        }
        preferences.view.engine = engine.or(preferences.view.engine.take());
        preferences.view.pet = pet.or(preferences.view.pet.take());
        preferences.view.reactions = reactions.or(preferences.view.reactions.take());
        preferences.view.page = page.or(preferences.view.page.take());
        preferences.view.instance = instance.or(preferences.view.instance.take());
        if let Some(id) = &session {
            crate::sessions::read(store, id)?;
        }
        let opened = session.clone();
        preferences.view.session = session.or(preferences.view.session.take());
        let picks = &mut preferences.look;
        picks.theme = theme.or(picks.theme.take());
        picks.variation = variation.or(picks.variation.take());
        picks.font = font.or(picks.font.take());
        picks.language = language.or(picks.language.take());
        // The check the app makes when it reads them: refuse what it would skip.
        let (shown, problems) = state::read_themes(store).0.with_preferences(&preferences, &fonts::installed());
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        if changes {
            state::write(store, state::PREFERENCES, None, &preferences)?;
        }
        // Last, when all of it can be shown: an ended session that is
        // opened is asked for again.
        if let Some(id) = &opened {
            crate::sessions::opened(store, id)?;
        }
        let page = preferences.view.page.as_deref().unwrap_or(crate::pages::OPENING);
        Ok(format!("showing {page} in {}, {}, in {}", shown.current().name, shown.variation_name(), shown.font))
    }
}

tool! {
    /// Open one thing that runs, as a press on its line in the window's
    /// list of what runs does: in the workspace, as a tab of the pane
    /// that has the focus (or where it is a tab already), and the
    /// workspace is the page shown. It is also the one its own page has
    /// open (an instance on the instance page, a session on the sessions
    /// page), by set_preferences with the id, so a session whose program
    /// has ended is started again, as there.
    fn open_running(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The id of an instance, e.g. "helper-1", or of a session, e.g. "shell-1".
        id: String,
    ) -> Result<String, String> {
        let (page, which) = if instances.open(&id).is_some() {
            (crate::running::INSTANCE_PAGE, "instance")
        } else if crate::sessions::read(store, &id).is_ok() {
            (crate::running::SESSIONS_PAGE, "session")
        } else {
            return Err(format!("{id}: nothing that runs has that id (an instance's, e.g. helper-1, or a session's, e.g. shell-1)"));
        };
        // It is a tab of the workspace, which is the page that shows it.
        let page = crate::workspace::act::listed(store, instances, page, &id)?;
        call_on(store, instances, "set_preferences", serde_json::json!({ "page": page, which: id }))
    }
}

tool! {
    /// Go to the next thing that needs you: an instance that waits for a
    /// yes or no, or a session whose program rang the bell, in the order
    /// the window's list of what runs shows them. It is opened as a press
    /// on its line opens it (open_running). Called again, it goes on to
    /// the one after the one shown, and round to the first after the last.
    /// When nothing needs you it says so, and changes nothing.
    fn open_next_waiting(
        store: &dyn Store,
        instances: &dyn Steered,
    ) -> Result<String, String> {
        let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
        let sessions = crate::sessions::shown::Shown::read(store, preferences.view.session.as_deref(), &mut Vec::new());
        let shown: Vec<dry_core::instances::Shown> = instances.list().into_iter().filter_map(|card| instances.open(&card.id)).collect();
        let running = crate::running::records(&shown, crate::instances::shown::On::ThisMachine, &sessions, preferences.view.instance.as_deref());
        let page = preferences.view.page.as_deref().unwrap_or(crate::pages::OPENING);
        // On the workspace's page, the one shown is its focused pane's.
        let running = crate::workspace::act::in_front(store, instances, running, page);
        match crate::running::next_waiting(&running, page) {
            Some(id) => call_on(store, instances, "open_running", serde_json::json!({ "id": id })),
            None => Err(crate::running::NOTHING_NEEDS_YOU.to_string()),
        }
    }
}

tool! {
    /// Open the command palette: in the app's window, a box over the page
    /// that lists what the app can do with one press (every page, everything
    /// that runs, what there is to start, the themes, the keys), to search
    /// and run. A window opens it when this is pressed or its chord is. An
    /// overlay is the window's own and kept in no state, so called from
    /// another program (dry --call) or by an agent this opens nothing, and
    /// answers with what the palette lists instead: a line each, its name,
    /// what kind of thing it is, its keys, and the call a press makes.
    fn open_palette(
        store: &dyn Store,
        instances: &dyn Steered,
        /// Words to search by, as typed in the palette: every word must
        /// occur in a line. Left out or blank: every line.
        query: Option<String>,
    ) -> Result<String, String> {
        let loaded = state::load_from(store, &fonts::installed(), instances, &network::Network::from_store(store), &[]);
        let lines = loaded.data.records(crate::palette::PALETTE);
        let matching = crate::palette::matching(query.as_deref().unwrap_or_default(), lines);
        if matching.is_empty() {
            return Err(format!("{}: nothing in the palette matches", query.unwrap_or_default().trim()));
        }
        Ok(matching.into_iter().map(|at| crate::palette::said(&lines[at])).collect::<Vec<String>>().join("\n"))
    }
}

tool! {
    /// Start a session: a program in a terminal, shown on the sessions
    /// page, where the person types into it. On a computer it is a program
    /// of their own, run on this computer as them. In a browser page it is
    /// the shell of a Linux machine of the session's own, inside the page,
    /// which reaches nothing outside itself. This only asks for it: the
    /// app's window opens the terminal when it next reads the state, so
    /// with no window open nothing runs yet. The new session is the one
    /// the server page shows, and a tab of the workspace's focused
    /// pane. With mode "connect" it is opened on the
    /// server this app is paired with, which is asked now, and shown and
    /// typed into here: that needs the server's switches for opening and
    /// seeing sessions, and for typing.
    fn start_session(
        store: &dyn Store,
        instances: &dyn Steered,
        /// What runs in its terminal: "shell" (the login shell), "claude" or
        /// "codex". A wrong one is answered with those there are. In a
        /// browser page only "shell" runs.
        kind: String,
        /// The folder the program starts in: its whole path, or one from
        /// the home folder, "~/notes". Left out or blank: the home folder.
        /// In a browser page it is always left out.
        folder: Option<String>,
        /// Where it runs: "native" (this machine) or "embedded" (a Linux
        /// machine of the app's own, which reaches no network until the
        /// person switches its network on, and then only the hosts on
        /// their list, never this Mac or the home network; only "shell"
        /// runs there, and a folder is refused) or "connect"
        /// (on the server this app is paired with: a kind that server has,
        /// and no folder). Left out or blank: what sessions are here, this
        /// machine on a computer.
        mode: Option<String>,
    ) -> Result<String, String> {
        let session = crate::sessions::start_in(store, &kind, mode.as_deref(), folder.as_deref())?;
        call_on(store, instances, "set_preferences", serde_json::json!({ "session": session.id }))?;
        // And it is a tab of the workspace's focused pane.
        crate::workspace::act::started(store, instances, &session.id);
        Ok(format!("{}: its terminal opens in the app's window, on the server page{}", session.id, shows_there(store, &session)))
    }
}

/// What a tool adds of a session that runs on another dry: which session,
/// on which server. Nothing for one that runs here.
fn shows_there(store: &dyn Store, session: &crate::sessions::Session) -> String {
    match crate::sessions::far::read(store, &session.id) {
        Ok(far) if session.mode == dry_core::machine::Mode::Connect => format!(". It shows {}, which runs there", far.place()),
        _ => String::new(),
    }
}

tool! {
    /// List the sessions of the server this app is paired with: each one's
    /// id there, its kind, how it stands and its folder's name, the kinds
    /// that server opens, and what this device may do there (see them, type
    /// into them, open new ones), saying which of the server's switches is
    /// off and how it is switched on there. The server is asked now. The
    /// list is kept for the server page.
    fn far_sessions(
        store: &dyn Store,
    ) -> Result<String, String> {
        crate::host::far_sessions(store)
    }
}

tool! {
    /// Attach to a session that runs on the server this app is paired with:
    /// it gets a session here, with an id of this app's own, that shows its
    /// terminal and types into it, as a remote control. Nothing is started
    /// or typed there by attaching. Seeing it needs the server's switch for
    /// seeing sessions, typing its switch for typing. Closing this app
    /// leaves it running there, and the next start attaches again.
    fn attach_session(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The session's id on the server, e.g. "shell-1", as far_sessions lists it.
        id: String,
    ) -> Result<String, String> {
        let session = crate::host::attach_there(store, &id)?;
        call_on(store, instances, "set_preferences", serde_json::json!({ "session": session.id }))?;
        Ok(format!("{}: attached{}", session.id, shows_there(store, &session)))
    }
}

tool! {
    /// Read what a session's terminal shows now, as text: its screen, a
    /// line each, without colours. Only the app that runs the session has
    /// its screen: the app's window, or the browser page. Called from
    /// another program (dry --call), it says the terminal is not open there.
    fn read_session(
        store: &dyn Store,
        /// The session's id, e.g. "shell-1".
        id: String,
    ) -> Result<String, String> {
        crate::sessions::read(store, &id)?;
        crate::terminals::read(&id, |terminal| terminal.screen.text()).ok_or_else(|| format!("{id}: its terminal is not open in this app, so there is no screen to read"))
    }
}

tool! {
    /// Stop a Linux machine a browser page runs, by the id of the session
    /// or the instance it belongs to. A session's: the session is stopped,
    /// as stop_session does. An instance's: the machine ends now, with what
    /// was only in its memory; the instance's next command starts a new
    /// one, with its kept files put back. On a computer or a phone there is
    /// none to stop.
    fn stop_kernel(
        store: &dyn Store,
        /// The machine's id: its session's, "shell-1", or its instance's, "helper-1".
        id: String,
    ) -> Result<String, String> {
        let of_a_session = crate::sessions::read(store, &id).is_ok_and(|session| session.mode == dry_core::machine::Mode::Embedded && session.state.alive());
        match of_a_session {
            true => crate::sessions::stop(store, &id),
            false => crate::host::stop_kernel(&id),
        }
    }
}

tool! {
    /// Let the Linux machine of a session fetch software from the hosts on
    /// your list (Alpine's packages, npm, PyPI, Maven Central, Debian), or
    /// let it reach no network again. This is the person's own yes: a
    /// machine's network is off until it is given, for each machine, and no
    /// model and no program inside the machine can give it. With it on, the
    /// machine reaches those hosts by name on ports 80 and 443 and nothing
    /// else: not this Mac, not the home network, no address given as
    /// numbers. It takes effect when the machine next starts; a no also
    /// drops what a running machine has open. In a browser page it is
    /// refused: a page cannot carry a network. The list is the file
    /// machines/hosts.md in the app's state, when you keep one there.
    fn allow_machine_network(
        store: &dyn Store,
        /// The session's id, e.g. "shell-1": one in a Linux machine of its own.
        id: String,
        /// "yes" to let its machine fetch from the hosts on the list, "no" for no network.
        answer: String,
    ) -> Result<String, String> {
        crate::sessions::machine::allow_network(store, &id, network::yes_or_no(&answer)?)
    }
}

tool! {
    /// Delete the disk of a session's Linux machine: everything installed or
    /// changed in the machine outside its work folder. The session is
    /// stopped first by the person; its next start begins on a fresh disk.
    /// Removing a session deletes its disk too.
    fn delete_machine_disk(
        store: &dyn Store,
        /// The session's id, e.g. "shell-1".
        id: String,
    ) -> Result<String, String> {
        crate::sessions::machine::delete_disk(store, &id)
    }
}

tool! {
    /// Stop a session: its terminal is closed, which ends its program. It
    /// stays in the list, as ended, and opening it starts it again. One that
    /// runs on another dry is stopped there: its server is asked now, and
    /// refuses while its switch for typing is off.
    fn stop_session(
        store: &dyn Store,
        /// The session's id, e.g. "shell-1".
        id: String,
    ) -> Result<String, String> {
        crate::sessions::stop(store, &id)
    }
}

tool! {
    /// Remove a session: its program is ended if it runs, and it leaves the
    /// list. Its id is not given to another. One that runs on another dry
    /// is only forgotten here, and runs on there, unless `there` is "yes".
    fn remove_session(
        store: &dyn Store,
        /// The session's id, e.g. "shell-1".
        id: String,
        /// For a session that runs on another dry: "yes" to remove it on
        /// its server too, which ends its program there (the server is
        /// asked now, and refuses while its switch for typing is off). Left
        /// out or "no": it is only forgotten here.
        there: Option<String>,
    ) -> Result<String, String> {
        match there.as_deref().map(network::yes_or_no).transpose()? {
            Some(true) => crate::sessions::remove_there(store, &id),
            _ => crate::sessions::remove(store, &id),
        }
    }
}

tool! {
    /// Add a page, a component, an object or a pet, or change one added before,
    /// from its Markdown: the same as a file in ui/, checked the same way.
    /// A new one is there at once; a page shows in the page list. A change
    /// to one that is there waits: what it takes away and adds is listed,
    /// and confirm_ui keeps it, or discard_ui drops it. With empty text,
    /// the change is to take it away. What the app ships cannot be changed,
    /// but for what its three pinned pages show (dashboard, home,
    /// settings): text saved under one of those names is shown in place of
    /// the shipped page, after the same check and the same wait, and
    /// reset_page puts the shipped one back. A pinned page is never taken
    /// away or renamed, so empty text is refused for one.
    /// When a model calls this, nothing waits: the person is shown the
    /// whole change first, and their yes keeps it.
    fn save_ui(
        store: &dyn Store,
        /// What it is: "object" (what is kept), "component" (how one record
        /// looks), "page" (what goes where) or "pet" (what lives beside it).
        kind: String,
        /// Its name: lower-case words with dashes between, e.g. "notes".
        name: String,
        /// Its Markdown, words on what it is first. An object: `## data`,
        /// then each value, `- title: text` (text, optional; list; one of
        /// some-object). A component: `## layout`, then its elements, a
        /// record's values in braces, `- card: {title}`; `- form` inside
        /// changes the record. A page: `## content`, then its elements,
        /// `- note-card: notes` (a component, and the object it shows) and
        /// `- form: notes` (adds one); `## left` and `## right` are the
        /// columns beside it. list_components gives all there is. A pet:
        /// its colours, its behaviour, its hooks (`- thinking: look-up`: what
        /// it does when something happens in the app), and for land that goes
        /// by, its layers and drawings; share_ui gives "journey" as a whole one.
        text: String,
    ) -> Result<String, String> {
        let folder = folder_of(&kind)?;
        // A pinned page always exists: its content changes, it never goes.
        let pinned = folder == "pages" && crate::pages::pinned(&name);
        if pinned && text.trim().is_empty() {
            return Err(crate::pages::stays(&name));
        }
        // A file with a mistake is refused here, before anything is kept.
        let (now, broken) = with_file(store, folder, &name, &text)?;
        let (file, pending) = (state::ui_file(folder, &name), state::pending_file(folder, &name));
        // What a pinned page shows until the person's own is kept is the
        // shipped one, so their first change waits as any change does.
        let kept = match state::read_text(store, &file)? {
            None if pinned => crate::pages::shipped(&name).map(str::to_string),
            kept => kept,
        };
        let Some(kept) = kept else {
            if text.trim().is_empty() {
                return Err(format!("{name}: there is no {kind} by that name to take away"));
            }
            // A new one is kept at once, so only when it breaks nothing
            // that is there: a change that waits is checked when confirmed.
            if !broken.is_empty() {
                return Err(format!("{name}: not added: it breaks\n{}", broken.join("\n")));
            }
            store.write_bytes(&file, text.as_bytes())?;
            let shows = match folder {
                "pages" => ": it shows in the page list",
                state::PETS => ": set_preferences picks it",
                _ => "",
            };
            return Ok(format!("added {kind} {name}{shows}"));
        };
        if kept == text {
            store.remove_bytes(&pending)?;
            return Ok(format!("{name}: no change"));
        }
        store.write_bytes(&pending, text.as_bytes())?;
        let changes = match folder {
            state::PETS => line_changes(&kept, &text),
            _ => state::ui(store, &mut Vec::new()).changes(&now, folder, &name),
        };
        let changes = if changes.is_empty() { "only its words are written another way".to_string() } else { changes.join("\n") };
        if !broken.is_empty() {
            return Ok(format!("{name}: this change waits, and cannot be kept: it breaks others; discard_ui drops it\n{changes}\nit breaks:\n{}", broken.join("\n")));
        }
        Ok(format!("{name}: this change waits; confirm_ui keeps it, discard_ui drops it\n{changes}"))
    }
}

tool! {
    /// One page, component, object or pet as one JSON value: what save_ui
    /// takes, so it can be copied under another name or sent to someone
    /// else. Give it to save_ui as it is.
    fn share_ui(
        store: &dyn Store,
        /// What it is, as save_ui names it.
        kind: String,
        /// Its name: one given to save_ui, or one the app ships.
        name: String,
    ) -> Result<String, String> {
        let folder = folder_of(&kind)?;
        let shipped = if folder == state::PETS { pet::shipped(&name) } else { dry_core::ui::shipped_text(folder, &name) };
        // A pinned page as it is shown: the person's own, when they keep one.
        let own = if folder == "pages" && crate::pages::pinned(&name) { state::read_text(store, &state::ui_file(folder, &name))? } else { None };
        let text = match (own, shipped) {
            (Some(text), _) => Some(text),
            (None, Some(text)) => Some(text.to_string()),
            (None, None) => state::read_text(store, &state::ui_file(folder, &name))?,
        };
        let text = text.ok_or_else(|| format!("{name}: there is no {kind} by that name"))?;
        serde_json::to_string_pretty(&serde_json::json!({ "kind": kind, "name": name, "text": text })).map_err(|e| e.to_string())
    }
}

tool! {
    /// Keep the change that save_ui left waiting: it shows from now on.
    fn confirm_ui(
        store: &dyn Store,
        /// What it is, as given to save_ui.
        kind: String,
        /// Its name, as given to save_ui.
        name: String,
    ) -> Result<String, String> {
        let folder = folder_of(&kind)?;
        let pending = state::pending_file(folder, &name);
        let text = state::read_text(store, &pending)?.ok_or_else(|| format!("{name}: no change waits"))?;
        // A pinned page is never taken away, however the change got here.
        if folder == "pages" && crate::pages::pinned(&name) && text.trim().is_empty() {
            return Err(crate::pages::stays(&name));
        }
        // Checked again: what the app has may have changed since.
        let (_, broken) = with_file(store, folder, &name, &text)?;
        if !broken.is_empty() {
            return Err(format!("{name}: not kept: it breaks\n{}", broken.join("\n")));
        }
        let file = state::ui_file(folder, &name);
        if text.trim().is_empty() {
            store.remove_bytes(&file)?;
            store.remove_bytes(&pending)?;
            return Ok(format!("{name}: taken away"));
        }
        store.write_bytes(&file, text.as_bytes())?;
        store.remove_bytes(&pending)?;
        Ok(format!("{name}: changed"))
    }
}

tool! {
    /// Drop the change that save_ui left waiting: it stays as it is.
    fn discard_ui(
        store: &dyn Store,
        /// What it is, as given to save_ui.
        kind: String,
        /// Its name, as given to save_ui.
        name: String,
    ) -> Result<String, String> {
        let pending = state::pending_file(folder_of(&kind)?, &name);
        state::read_text(store, &pending)?.ok_or_else(|| format!("{name}: no change waits"))?;
        store.remove_bytes(&pending)?;
        Ok(format!("{name}: the change was dropped"))
    }
}

tool! {
    /// Keep the person's own keys file, whole, or take it away: which
    /// chord calls which tool, on top of the app's own keys and the shown
    /// theme's. It is checked first, every chord and every tool it names,
    /// and with one mistake nothing is kept and each mistake is said. A
    /// chord bound here replaces the app's own, and `nothing` in place of
    /// a tool takes a chord away. With empty text the file is taken away,
    /// so only the app's own keys and the theme's are in force.
    /// open_palette lists the keys in force.
    fn save_keys(
        store: &dyn Store,
        /// The whole file: a line of words on what it is, a blank line,
        /// "## keys", then a line for each chord, "- cmd-k: open-palette",
        /// with what the tool is called with inside it, indented,
        /// "  - page: home". A chord is the keys held (cmd,
        /// ctrl, alt, shift), then a letter, a digit, f1 to f12 or a key's
        /// name (enter, space, comma, slash, up), with dashes between. A
        /// tool is written with dashes: set-preferences.
        text: String,
    ) -> Result<String, String> {
        let file = crate::keys::FILE;
        if text.trim().is_empty() {
            store.remove_bytes(file)?;
            return Ok(format!("{file}: taken away; the app's own keys are in force"));
        }
        // Checked whole before anything is kept, as the app checks it when it reads it.
        let bound = crate::keys::read(file, &text).map_err(|problems| problems.join("\n"))?;
        store.write_bytes(file, text.as_bytes())?;
        Ok(format!("{file}: kept, {} of your own; they are in force from the next refresh", if bound.len() == 1 { "1 chord".to_string() } else { format!("{} chords", bound.len()) }))
    }
}

tool! {
    /// Everything a page can show. `ui`: the elements, components and
    /// objects a file given to save_ui may name, what each is and takes.
    /// `components`: what place_component puts on the main page, described
    /// the way a tool's arguments are.
    fn list_components(
        store: &dyn Store,
    ) -> Result<String, String> {
        let list: Vec<Description> = components::all().iter().map(|entry| entry.describe()).collect();
        let ui = state::ui(store, &mut Vec::new()).describe();
        serde_json::to_string_pretty(&serde_json::json!({ "components": list, "ui": ui })).map_err(|e| e.to_string())
    }
}

tool! {
    /// Put a component on the main page, last in its region, or change the
    /// one with that id. Nothing changes if the component is unknown, the
    /// data is not what it takes, or the region is not one the page has.
    fn place_component(
        store: &dyn Store,
        /// Which component, e.g. "input": one of those list_components lists.
        component: String,
        /// Its id on the page: letters a-z, digits and dashes. Left out, the
        /// next free one, e.g. "input-2". Placing an id again changes it.
        id: Option<String>,
        /// Its data, as list_components describes it, e.g.
        /// { "placeholder": "Your name" }.
        data: Option<BTreeMap<String, String>>,
        /// Where on the page it sits: header, left, content, right or footer.
        /// Left out: where it already is, or content for a new one.
        region: Option<String>,
    ) -> Result<String, String> {
        let entry = components::find(&component)?;
        let data: Vec<(String, String)> = data.unwrap_or_default().into_iter().collect();
        entry.check(&data)?;
        let region = region.as_deref().map(Region::from_name).transpose()?;
        // None kept yet: an empty page.
        let mut page: Page = state::changeable(state::read_or_new(store, state::PAGE))?;
        let id = match id {
            Some(id) if !id.is_empty() && id == plain(&id) => id,
            Some(id) => return Err(format!("{id:?}: an id is letters a-z, digits and dashes")),
            None => (1..).map(|n| format!("{component}-{n}")).find(|id| !page.has(id)).expect("some number is free"),
        };
        let region = region.unwrap_or_else(|| page.components.iter().find(|placed| placed.id == id).map_or(Region::Content, |placed| placed.region));
        let changed = page.place(Placed { id: id.clone(), component: component.clone(), data, region });
        state::write(store, state::PAGE, None, &page)?;
        Ok(format!("{id}: {component} {}", if changed { "changed" } else { "placed" }))
    }
}

tool! {
    /// Keep a record the pages show, e.g. a project, or change the one with
    /// that id: give all its values again. With an id and no values, the
    /// record is removed. Of the app's own it takes "preferences", "themes"
    /// (a new one) and "tokens" (a theme's value).
    fn save_data(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The object it is a record of, e.g. "projects". A wrong one is
        /// answered with those there are.
        place: String,
        /// What it says, e.g. { "title": "My project" }; a list has commas
        /// between.
        values: Option<BTreeMap<String, String>>,
        /// Its id: letters a-z, digits and dashes. Left out, the next free
        /// one, e.g. "projects-2".
        id: Option<String>,
    ) -> Result<String, String> {
        let ui = state::ui(store, &mut Vec::new());
        let place = ui.place(&place)?;
        if place.live {
            return live::save(store, instances, place, id.as_deref(), values.as_ref());
        }
        let name = state::data_name(place);
        let mut kept: Records = state::changeable(state::read_or_new(store, &name))?;
        if let Some(id) = id.as_deref().filter(|id| id.is_empty() || *id != plain(id)) {
            return Err(format!("{id:?}: an id is letters a-z, digits and dashes"));
        }
        let Some(values) = values else {
            let id = id.ok_or("say which record to remove, or what a new one says")?;
            let shown = Data::new(&ui, |_| kept.records.clone());
            if !shown.records(&place.name).iter().any(|record| record.id == id) {
                return Err(format!("{id}: no such record in {}", place.name));
            }
            // One the app ships is in the app: that it was removed is kept.
            match place.ships(&id) {
                true => kept.keep(Record { id: id.clone(), values: Vec::new() }),
                false => kept.remove(&id),
            };
            state::write(store, &name, None, &kept)?;
            return Ok(format!("{id}: removed"));
        };
        // A box left blank is a value not given.
        let values: Vec<(String, String)> = values.into_iter().map(|(name, words)| (name, words.trim().to_string())).filter(|(_, words)| !words.is_empty()).collect();
        place.check(&values)?;
        let id = id.unwrap_or_else(|| {
            let taken = |id: &str| place.ships(id) || kept.records.iter().any(|record| record.id == id);
            (1..).map(|n| format!("{}-{n}", place.name)).find(|id| !taken(id)).expect("some number is free")
        });
        let changed = kept.keep(Record { id: id.clone(), values });
        state::write(store, &name, None, &kept)?;
        Ok(format!("{id}: {}", if changed { "changed" } else { "kept" }))
    }
}

tool! {
    /// Start a new instance: an agent with a run, and a folder of its own or
    /// one of the person's, shown on the home page among its engine's runs. It waits for its first words, given with
    /// say_to_instance (start_run does both at once). When it cannot reach a model, it is kept all the
    /// same, and its card says what to put right before retry_instance.
    fn start_instance(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The engine it runs, of those the app carries: "helper" when left
        /// out, "builder", which works in phases (plan, build, prove), or
        /// "designer", which changes the app itself with the app's tools.
        engine: Option<String>,
        /// The model it asks, by its endpoint file's name: "local" for
        /// models/local.md in the state folder. Left out: the one the engine
        /// names, else "local".
        model: Option<String>,
        /// The folder of the person's it works in: its whole path, or one
        /// from the home folder, "~/notes". Left out or blank: a new folder
        /// of its own. Its file tools stay inside the folder; a command it
        /// runs in the terminal can reach further, and asks first.
        folder: Option<String>,
        /// A page's name, e.g. "server": the app goes to that page, and the
        /// new instance is the one it shows. Left out: nothing is opened.
        open: Option<String>,
    ) -> Result<String, String> {
        if !instances.may_start() {
            return Err("The server this app is connected to does not let its clients start instances.".to_string());
        }
        let engine = engine.unwrap_or_else(|| crate::instances::ENGINE.to_string());
        let folder = folder.filter(|folder| !folder.trim().is_empty());
        let ids = || instances.list().into_iter().map(|instance| instance.id).collect::<Vec<String>>();
        let before = ids();
        let said = instances.start(&engine, model.as_deref(), folder.as_deref())?;
        // The new one is the one that was not there before.
        if let (Some(page), Some(id)) = (open, ids().into_iter().find(|id| !before.contains(id))) {
            call_on(store, instances, "set_preferences", serde_json::json!({ "page": page, "instance": id }))?;
        }
        Ok(said)
    }
}

tool! {
    /// Start a run with its first words, in one call: a new instance of an
    /// engine, told what to do at once, and made the open one. What the
    /// home page's box does. While no model is kept here nothing is
    /// started, and the answer says what is missing and where to add it.
    fn start_run(
        store: &dyn Store,
        instances: &dyn Steered,
        /// What the run should do: its first words.
        words: String,
        /// The engine it runs: "helper", "builder" or "designer". Left out: the one
        /// the home page shows.
        engine: Option<String>,
        /// A page's name, e.g. "home": the app goes to that page. Left
        /// out: the page shown stays, and the run is still the open one.
        open: Option<String>,
    ) -> Result<String, String> {
        if words.trim().is_empty() {
            return Err(crate::board::NO_WORDS.to_string());
        }
        if !instances.may_start() {
            return Err("The server this app is connected to does not let its clients start instances.".to_string());
        }
        // Asked before anything is started: a run with no model to ask
        // would only be kept to fail.
        if instances.kept_here() && crate::instances::models::names(store).is_empty() {
            return Err(crate::board::NO_MODEL.to_string());
        }
        let engine = engine.unwrap_or_else(|| crate::board::home_engine(store, &state::read_or_new(store, state::PREFERENCES)));
        let ids = || instances.list().into_iter().map(|instance| instance.id).collect::<Vec<String>>();
        let before = ids();
        let started = instances.start(&engine, None, None)?;
        // The new one is the one that was not there before.
        let Some(id) = ids().into_iter().find(|id| !before.contains(id)) else { return Ok(started) };
        instances.act(Action::Say { id: id.clone(), words }).map_err(|problem| format!("{started}, but its first words were not told: {}", problem.error))?;
        let mut shows = serde_json::json!({ "instance": id });
        if let Some(page) = open {
            shows["page"] = page.into();
        }
        call_on(store, instances, "set_preferences", shows)?;
        Ok(format!("{started}, and told its first words"))
    }
}

tool! {
    /// Go to one thing, as a press on its tile on the dashboard does: a
    /// run ("run:helper-1": the home page, with that instance open and its
    /// engine shown), a session ("session:shell-1": the server page, with
    /// it open), an engine ("engine:builder": the home page showing it) or a
    /// page ("page:settings/models").
    fn go_to(
        store: &dyn Store,
        instances: &dyn Steered,
        /// What to go to: a kind, a colon, a name, e.g. "run:helper-1".
        to: String,
    ) -> Result<String, String> {
        use crate::board::Place;
        let home = crate::pages::HOME;
        match Place::read(&to)? {
            Place::Run(id) => call_on(store, instances, "set_preferences", serde_json::json!({ "page": home, "instance": id })),
            Place::Session(id) => call_on(store, instances, "set_preferences", serde_json::json!({ "page": crate::running::SESSIONS_PAGE, "session": id })),
            Place::Engine(name) => call_on(store, instances, "set_preferences", serde_json::json!({ "page": home, "engine": name })),
            Place::Page(name) => call_on(store, instances, "set_preferences", serde_json::json!({ "page": name })),
        }
    }
}

tool! {
    /// Put a pinned page (dashboard, home or settings) back as the app
    /// ships it: the content saved for it with save_ui is forgotten, and
    /// so is a change to it that still waited.
    fn reset_page(
        store: &dyn Store,
        /// The pinned page's name: "dashboard", "home" or "settings".
        page: String,
    ) -> Result<String, String> {
        crate::pages::reset(store, &page)
    }
}

tool! {
    /// Tell an instance something: the task to start, or what to do next.
    /// It is heard between two steps, never in the middle of a tool.
    fn say_to_instance(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1".
        id: String,
        /// What to tell it.
        words: String,
    ) -> Result<String, String> {
        instances.act(Action::Say { id, words }).map_err(|problem| problem.error)
    }
}

tool! {
    /// Answer the question an instance waits on: whether the tool call it
    /// shows may run. A no goes back to its model, which decides what next.
    fn answer_instance(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1".
        id: String,
        /// "yes" or "no".
        answer: String,
        /// The id of the call the person was shown, e.g. "call-2", as the
        /// instance's question gives it: the answer is refused when another
        /// call waits now, so a yes never reaches a call no one saw.
        call: String,
    ) -> Result<String, String> {
        let yes = network::yes_or_no(&answer)?;
        instances.act(Action::Allow { id, call, yes }).map_err(|problem| problem.error)
    }
}

tool! {
    /// List the MCP servers an instance's engine names: for each, the
    /// command that starts it, the environment variables it is passed (by
    /// name only), whether the person said yes to starting it, whether its
    /// program runs now and under which process id, and its tools as a
    /// model calls them (server.tool) once it listed them. A server is a
    /// program started for the instance when a tool of it is first needed,
    /// after the person's yes; stop_instance ends it.
    fn list_mcp(
        store: &dyn Store,
        /// The instance's id, e.g. "helper-1".
        id: String,
    ) -> Result<String, String> {
        crate::instances::servers_shown(store, &id)
    }
}

tool! {
    /// Stop an instance's run. Every call not yet done is closed, and it
    /// waits until it is told something again.
    fn stop_instance(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1".
        id: String,
    ) -> Result<String, String> {
        instances.act(Action::Stop { id }).map_err(|problem| problem.error)
    }
}

tool! {
    /// Try an instance again after it failed: once its card's reason is
    /// put right (a model file made, a server started), its run goes on.
    fn retry_instance(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1".
        id: String,
    ) -> Result<String, String> {
        instances.act(Action::Again { id }).map_err(|problem| problem.error)
    }
}

tool! {
    /// Shorten an instance's run: its model writes notes on the work so far
    /// and carries on from them, so it has less to read. The turns stay in
    /// the run. One whose model file says what it `holds` does this by itself.
    fn shorten_instance(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1".
        id: String,
    ) -> Result<String, String> {
        instances.act(Action::Shorten { id }).map_err(|problem| problem.error)
    }
}

tool! {
    /// Change the model an instance asks, from now on; its run stays. Its
    /// endpoint file is read again, so the same name takes in a file that
    /// was edited. One that failed goes on. With only the address changed, a
    /// reply already being waited for is still taken: stop it first to ask
    /// again at once.
    fn change_model(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1".
        id: String,
        /// The model, by its endpoint file's name, e.g. "local".
        model: String,
    ) -> Result<String, String> {
        instances.change_model(&id, &model)
    }
}

tool! {
    /// Keep an endpoint file: where a model is reached, and in which API, as
    /// models/<name>.md in the app's state (a browser page keeps it in its
    /// own storage). start_instance asks it by that name. A file with a
    /// mistake is refused; a key is never written in it, only the name of
    /// the environment variable that holds one.
    fn save_model(
        store: &dyn Store,
        /// Its name, as start_instance's model takes it, e.g. "local".
        name: String,
        /// The file: a line on what it is, then "## endpoint" and its lines,
        /// e.g. "- api: chat", "- address: http://127.0.0.1:8873/v1",
        /// "- model: the-models-name", and "- holds: 131072" when it is known
        /// how many tokens the model can have in front of it at once.
        text: String,
    ) -> Result<String, String> {
        crate::instances::save_model(store, &name, &text)
    }
}

tool! {
    /// Ask a model server which models it has, at <address>/models, and
    /// keep the list for the models page; keep_model keeps one of them.
    /// Not from a browser page.
    fn look_at_models(
        store: &dyn Store,
        /// The server's address, up to the version, e.g. "http://127.0.0.1:1234/v1".
        address: String,
        /// The name of the environment variable that holds the server's key,
        /// e.g. "OPENAI_API_KEY". Never the key itself. Left out: no key.
        key: Option<String>,
    ) -> Result<String, String> {
        crate::instances::models::look(store, &address, key.as_deref().unwrap_or_default())
    }
}

tool! {
    /// Keep one of the models look_at_models found, to be asked: an
    /// endpoint file that speaks the chat API at that server.
    fn keep_model(
        store: &dyn Store,
        /// The model's name, as the server gave it.
        model: String,
        /// The name an instance asks it by: letters a-z, digits and dashes.
        /// Left out: made from the model's own name.
        name: Option<String>,
    ) -> Result<String, String> {
        crate::instances::models::keep_looked(store, &model, name.as_deref())
    }
}

tool! {
    /// Keep a program on this computer as a model to ask, e.g. "claude -p"
    /// or "codex exec": it is given the prompt on its input, and what it
    /// writes is the answer. It uses its own tools, not this app's, and
    /// runs as the person. Only a computer can ask it, not a browser page.
    fn add_command_model(
        store: &dyn Store,
        /// The name an instance asks it by, e.g. "claude".
        name: String,
        /// The command, as typed in a terminal, e.g. "claude -p".
        command: String,
    ) -> Result<String, String> {
        crate::instances::models::keep_command(store, &name, &command)
    }
}

tool! {
    /// Turn this app's server on or off. On, devices on the home network that
    /// were paired with it can see and steer its instances. The window starts
    /// or stops it as soon as it reads the state again.
    fn serve(
        store: &dyn Store,
        /// "yes" to turn it on, "no" to turn it off.
        on: String,
    ) -> Result<String, String> {
        network::switch(store, network::yes_or_no(&on)?)
    }
}

tool! {
    /// Open "Pair a device" on the server: a new code, its link and QR picture,
    /// and the words the other device must show. Or close it: no code is open.
    /// A code works once, for 5 minutes. Given `as`, the code is for this
    /// machine's one remote control: the phone that scans its QR picture is let
    /// in with that grant, asked of it alone and of no switch, and takes the
    /// place of the remote control there was at the moment it pairs. Opening a
    /// code turns the server on: it then listens on the home network.
    fn pair_device(
        store: &dyn Store,
        /// "yes" to open it with a new code, "no" to close it.
        open: String,
        /// Left out, an ordinary pairing. "watch": the phone that pairs sees, and
        /// changes nothing. "control": it types as you, as powerful as SSH.
        r#as: Option<String>,
        /// How the link of a remote control's code names this machine: "name",
        /// by its name on the home network when it has one (the default), or
        /// "address", for a phone that does not find the name.
        by: Option<String>,
    ) -> Result<String, String> {
        let open = network::yes_or_no(&open)?;
        let grant = r#as.as_deref().map(dry_core::remote::Grant::named).transpose()?;
        let by_name = match by.as_deref() {
            None | Some("name") => true,
            Some("address") => false,
            Some(other) => return Err(format!("{other:?}: the link names this machine by name or by address")),
        };
        match (open, grant, by) {
            (true, Some(grant), _) => network::pairing_as(store, grant, by_name, seconds_now()),
            (false, Some(_), _) => Err("as: a grant is given to a code that is opened; to close the open one, give only open: no".to_string()),
            (_, None, Some(_)) => Err("by: only a code for a remote control (as: watch or control) is shown by name or by address".to_string()),
            (open, None, None) => network::pairing(store, open, seconds_now()),
        }
    }
}

tool! {
    /// Say which page this machine's server answers a phone's browser with
    /// (the app's browser build, which the phone that scans the QR picture
    /// opens): the folder DRY_WEB names, else the build fetched into the state
    /// folder, with its version and size; or why none is served.
    fn web_client(
        store: &dyn Store,
    ) -> Result<String, String> {
        crate::host::web_client(store)
    }
}

tool! {
    /// Fetch the page this machine's server answers a phone's browser with,
    /// once, from the app's published site, and keep it in the state folder:
    /// about 8 MiB travel. Every file is kept only when its size and SHA-256
    /// are the ones the site lists, and the build is served only when all of
    /// it is in. It reaches the network, so only the person asks for it, never
    /// a model; and it answers when the fetch is done (`dry web fetch` in a
    /// terminal shows each step as it happens).
    fn fetch_web_client(
        store: &dyn Store,
    ) -> Result<String, String> {
        crate::host::fetch_web_client(store)
    }
}

tool! {
    /// Remove a paired device: from its next request on, the server refuses it.
    fn forget_device(
        store: &dyn Store,
        /// The device's id, e.g. "d1", as the server's list names it.
        id: String,
    ) -> Result<String, String> {
        crate::host::forget_device(store, &id)
    }
}

tool! {
    /// Change what a paired device may do, from its next request on: it is then
    /// asked of this grant alone, and of none of the switches for paired
    /// devices. Called at this machine only: no device can ask for a grant.
    fn grant_device(
        store: &dyn Store,
        /// The device's id, e.g. "d2", as the server's list names it.
        id: String,
        /// "watch": it sees, and changes nothing. "control": it types as you, as
        /// powerful as SSH.
        grant: String,
    ) -> Result<String, String> {
        crate::host::grant_device(store, &id, dry_core::remote::Grant::named(&grant)?)
    }
}

tool! {
    /// Let paired devices start new instances on this app's server, or only
    /// steer the ones started here.
    fn allow_starting(
        store: &dyn Store,
        /// "yes" to let them start instances, "no" to let them only steer.
        answer: String,
    ) -> Result<String, String> {
        network::allow_starting(store, network::yes_or_no(&answer)?)
    }
}

tool! {
    /// Let paired devices answer an instance's questions on this app's
    /// server (a yes runs the command on this machine), or answer them only
    /// here. On until switched off.
    fn allow_answering(
        store: &dyn Store,
        /// "yes" to let them answer, "no" to answer only here.
        answer: String,
    ) -> Result<String, String> {
        network::allow_answering(store, network::yes_or_no(&answer)?)
    }
}

tool! {
    /// Let paired devices see the sessions on this app's server: the list,
    /// each terminal's screen, and what each program writes as it writes.
    /// Off until switched on.
    fn allow_seeing_sessions(
        store: &dyn Store,
        /// "yes" to let them see the sessions, "no" to show them only here.
        answer: String,
    ) -> Result<String, String> {
        network::allow_seeing_sessions(store, network::yes_or_no(&answer)?)
    }
}

tool! {
    /// Let paired devices type into the sessions on this app's server, size
    /// them, stop them and remove them. That gives every paired device a
    /// shell on this machine, as the person: as powerful as SSH. Off until
    /// switched on.
    fn allow_typing(
        store: &dyn Store,
        /// "yes" to let them type, "no" to type only here.
        answer: String,
    ) -> Result<String, String> {
        network::allow_typing(store, network::yes_or_no(&answer)?)
    }
}

tool! {
    /// Let paired devices open sessions on this app's server: one of the
    /// kinds there are (never a command of their own), in the home folder
    /// (never a folder of their choosing). Off until switched on.
    fn allow_opening_sessions(
        store: &dyn Store,
        /// "yes" to let them open sessions, "no" to open them only here.
        answer: String,
    ) -> Result<String, String> {
        network::allow_opening_sessions(store, network::yes_or_no(&answer)?)
    }
}

tool! {
    /// Connect to a server by the link its pairing card shows: pair with it,
    /// and show and steer its instances from here. Kept, so the next start
    /// connects again.
    fn connect_by_link(
        store: &dyn Store,
        /// The link, e.g. "https://192.168.1.20:8443/#pair=ABC234&pin=…".
        link: String,
    ) -> Result<String, String> {
        crate::host::connect_by_link(store, &link)
    }
}

tool! {
    /// Look at a server by its address, before pairing by code: says its name
    /// and the check words its own screen must show too. Then pair_with_server.
    fn look_at_server(
        store: &dyn Store,
        /// The address the server shows, e.g. "192.168.1.20:8443".
        address: String,
    ) -> Result<String, String> {
        crate::host::look_at_server(store, &address)
    }
}

tool! {
    /// Pair with the server look_at_server looked at, by the code it shows.
    /// Give it only when the server's screen shows the same check words.
    fn pair_with_server(
        store: &dyn Store,
        /// The code, e.g. "ABC-234".
        code: String,
    ) -> Result<String, String> {
        crate::host::pair_with_server(store, &code)
    }
}

tool! {
    /// Disconnect from the server: the instances shown are this app's own again.
    fn disconnect(
        store: &dyn Store,
    ) -> Result<String, String> {
        crate::host::disconnect(store)
    }
}

/// The time now, in seconds since 1970. A clock set before 1970 reads as 0.
pub(crate) fn seconds_now() -> u64 {
    match web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH) {
        Ok(since) => since.as_secs(),
        Err(_) => 0,
    }
}

// The workspace's tools (`workspace/act.rs` does what each says).
mod workspace;

// Who may call each tool (`may.rs`), a model's call of one (`model.rs`),
// and a tool run on a store that keeps nothing (`trial.rs`).
pub mod may;
pub mod model;
mod trial;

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
fn copy_of_mine(store: &dyn Store, shipped: &Theme) -> Result<Value, String> {
    for number in 1.. {
        let name = if number == 1 { format!("My {}", shipped.name) } else { format!("My {} {number}", shipped.name) };
        let folder = folder_for(&name)?;
        match state::read_theme(store, &folder) {
            Some((kept, _)) if is_but_a_wallpaper_away(&kept, shipped) => return Ok(serde_json::json!({ "name": kept.name })),
            Some(_) => {}
            // (A theme that is there and cannot be read is not written over.)
            None if store.names(state::THEMES).contains(&folder) => {}
            None => {
                let mut copy: Value = serde_json::from_str(&call(store, "share_theme", serde_json::json!({ "theme": shipped.name }))?).map_err(|problem| problem.to_string())?;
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
fn values_of(theme: &Theme) -> Value {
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

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::instances;
    use crate::store::{Files, Found, Database};
    use base64::Engine;
    use serde_json::json;
    use std::path::Path;

    /// A page saved while the app runs shows at once; a change to it waits
    /// until it is confirmed, or is dropped. Kept the same in both stores.
    #[test]
    fn a_saved_page_shows_and_its_change_waits() {
        let root = std::env::temp_dir().join(format!("dry-pages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            let save = |text: &str| call(store, "save_ui", json!({ "kind": "page", "name": "notes", "text": text }));
            let shown = || state::load(store, &[]);
            assert_eq!(save("## content\n- label: Notes\n"), Ok("added page notes: it shows in the page list".into()));
            assert!(shown().ui.page("notes").is_ok());
            assert_eq!(call(store, "set_preferences", json!({ "page": "notes" })).map(|said| said.starts_with("showing notes")), Ok(true));
            assert_eq!(shown().shown.map(|page| page.name.to_string()), Some("notes".into()));

            let said = save("## content\n- label: Notes\n- button: Add\n").unwrap();
            assert!(said.ends_with("+ content: button: Add"), "{said}");
            assert_eq!(shown().pending, ["notes"]);
            // The dashboard says so.
            let waits: Vec<String> = shown().data.records("notices").iter().map(|notice| notice.words("title").to_string()).collect();
            assert_eq!(waits, ["A change to notes waits"]);
            // Still drawn as it was until the change is kept.
            assert_eq!(shown().shown.unwrap().fill(&Default::default()).nodes.len(), 1);
            assert_eq!(call(store, "discard_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: the change was dropped".into()));
            assert!(shown().pending.is_empty());
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "notes" })), Err("notes: no change waits".into()));

            save("## content\n- label: Notes\n- button: Add\n").unwrap();
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: changed".into()));
            assert_eq!(shown().shown.unwrap().fill(&Default::default()).nodes.len(), 2);

            assert_eq!(call(store, "save_ui", json!({ "kind": "page", "name": "server", "text": "## content\n- label: A\n" })), Err("pages/server.md: `server` is a page the app ships: another name".into()));
            assert!(save("## content\n- nothing-like-it: A\n").is_err());
            assert!(shown().notes.is_empty(), "{:?}", shown().notes);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A model to ask, kept as the tests need one: its endpoint file.
    const A_MODEL: &[u8] = b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

    /// No tool takes a pinned page away, by either way there is: saving
    /// it with no text, or confirming a change that would. Each is refused
    /// with the sentence that says why and what to do instead, the page is
    /// still shown as shipped, and nothing was kept. Kept the same in both stores.
    #[test]
    fn a_pinned_page_is_never_taken_away_by_any_tool_that_could() {
        let root = std::env::temp_dir().join(format!("dry-pinned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            for page in dry_core::ui::PINNED {
                let stays = Err(format!("{page}: a pinned page (dashboard, home, settings), so it is never taken away or renamed, and stays in the page list. What it shows can be changed; reset_page puts it back as shipped."));
                assert_eq!(call(store, "save_ui", json!({ "kind": "page", "name": page, "text": "" })), stays);
                assert_eq!(call(store, "save_ui", json!({ "kind": "page", "name": page, "text": "  \n" })), stays);
                assert!(store.all().is_empty(), "{page}: a refusal keeps nothing: {:?}", store.all());
                // A change to take it away, written where a change waits by
                // some other hand, is refused when it is to be kept.
                store.write_bytes(&state::pending_file("pages", page), b"").unwrap();
                assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": page })), stays);
                assert_eq!(call(store, "discard_ui", json!({ "kind": "page", "name": page })), Ok(format!("{page}: the change was dropped")));
                // It is there, as shipped, and listed where it always is.
                let loaded = state::load(store, &[]);
                assert_eq!(loaded.ui.page(page).unwrap().fill(&loaded.data), Ui::shipped().page(page).unwrap().fill(&loaded.data), "{page}");
            }
            let listed: Vec<String> = crate::pages::in_order(&state::load(store, &[]).ui).into_iter().map(|page| page.name.to_string()).collect();
            assert_eq!((listed[0].as_str(), listed[1].as_str()), ("dashboard", "home"));
            assert_eq!(listed.iter().position(|name| name == "settings"), Some(listed.len() - 5), "settings closes the list, with the four pages under it: {listed:?}");
            // A page that is not pinned is taken away as before, and is no
            // way to rename a pinned one: the pinned one is still there.
            assert_eq!(call(store, "save_ui", json!({ "kind": "page", "name": "board", "text": "## content\n- label: Mine\n" })), Ok("added page board: it shows in the page list".into()));
            assert!(call(store, "save_ui", json!({ "kind": "page", "name": "board", "text": "" })).unwrap().starts_with("board: this change waits"));
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "board" })), Ok("board: taken away".into()));
            assert!(state::load(store, &[]).ui.page("dashboard").is_ok());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// What a pinned page shows can be changed: the change waits, as any
    /// change does, and once confirmed the person's own page is shown in
    /// the shipped one's place in the list. A change that fails the check
    /// is refused with the check's sentences before anything is kept.
    /// reset_page puts the shipped one back. Kept the same in both stores.
    #[test]
    fn a_pinned_pages_content_is_changed_checked_first_and_put_back_as_shipped() {
        let root = std::env::temp_dir().join(format!("dry-pinned-content-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            let save = |text: &str| call(store, "save_ui", json!({ "kind": "page", "name": "dashboard", "text": text }));
            let first = |store: &dyn Store| {
                let loaded = state::load(store, &[]);
                let nodes = loaded.ui.page("dashboard").unwrap().fill(&loaded.data).nodes;
                format!("{:?}", nodes[0].element).split([' ', '{']).next().unwrap_or_default().to_string()
            };
            let names = |store: &dyn Store| crate::pages::in_order(&state::load(store, &[]).ui).into_iter().map(|page| page.name.to_string()).collect::<Vec<String>>();
            let (as_shipped, listed) = (first(store), names(store));
            assert_eq!(as_shipped, "Columns");

            // Broken: an element there is none of, then a component that
            // cannot show its object. Refused, and nothing is kept.
            let unknown = save("## content\n- nothing-like-it: A\n").unwrap_err();
            assert!(unknown.starts_with("pages/dashboard.md, line 2: `nothing-like-it`: not an element ("), "{unknown}");
            let wrong = save("## content\n- thing-tile: themes\n").unwrap_err();
            assert!(wrong.starts_with("pages/dashboard.md, line 2:") && wrong.contains("thing-tile cannot show themes"), "{wrong}");
            assert!(store.all().is_empty(), "a refused change keeps nothing: {:?}", store.all());
            assert_eq!(first(store), as_shipped);

            // A page of the person's own: it waits, saying what goes and comes.
            let mine = "My own.\n\n## content\n- label.heading: Mine\n- grid\n  - thing-tile: run-tiles\n    - empty: No run yet\n";
            let said = save(mine).unwrap();
            assert!(said.starts_with("dashboard: this change waits; confirm_ui keeps it, discard_ui drops it\n- content: columns"), "{said}");
            assert!(said.contains("\n+ content: label.heading: Mine"), "{said}");
            assert_eq!(first(store), as_shipped, "until it is confirmed the shipped one shows");
            assert_eq!(state::load(store, &[]).pending, ["dashboard"]);
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "dashboard" })), Ok("dashboard: changed".into()));
            assert_eq!(first(store), "Label");
            assert_eq!(names(store), listed, "its own content, in the same place of the list");
            assert!(state::load(store, &[]).notes.is_empty());
            // It is shared as it is shown, and the same text again is no change.
            let shared: Value = serde_json::from_str(&call(store, "share_ui", json!({ "kind": "page", "name": "dashboard" })).unwrap()).unwrap();
            assert_eq!(shared["text"], mine);
            assert_eq!(save(mine), Ok("dashboard: no change".into()));
            // A broken change to the person's own is refused the same way.
            assert!(save("## content\n- nothing-like-it: A\n").is_err());
            assert_eq!(first(store), "Label");

            // Back as shipped: their own is forgotten, and a change that waited.
            save("## content\n- label: Another\n").unwrap();
            assert_eq!(call(store, "reset_page", json!({ "page": "dashboard" })), Ok("dashboard: as shipped again".into()));
            assert_eq!(first(store), as_shipped);
            assert!(state::load(store, &[]).pending.is_empty());
            assert_eq!(call(store, "reset_page", json!({ "page": "dashboard" })), Ok("dashboard: already as shipped".into()));
            let shared: Value = serde_json::from_str(&call(store, "share_ui", json!({ "kind": "page", "name": "dashboard" })).unwrap()).unwrap();
            assert_eq!(shared["text"], dry_core::ui::shipped_text("pages", "dashboard").unwrap());
            // Only a pinned page has a shipped one to go back to.
            assert_eq!(
                call(store, "reset_page", json!({ "page": "server" })),
                Err("server: not a pinned page (dashboard, home, settings). Only those have a shipped page to go back to; one you saved is changed or taken away with save_ui.".into())
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The home page's box: first words start a run of the engine the page
    /// shows and tell it them, in one call, and the run is the open one on
    /// the home page. With no model kept nothing is started, and the answer
    /// says what is missing and where to add it.
    #[test]
    fn a_new_run_is_started_and_told_its_first_words_in_one_press() {
        let store = Database::in_memory();
        let press = |words: &str| {
            let values = [("words".to_string(), words.to_string())].into_iter().collect();
            live::save(&store, &Kept::new(&store), Ui::shipped().place("new-run").unwrap(), Some("new-run"), Some(&values))
        };
        let view = || state::read_or_new::<Preferences>(&store, state::PREFERENCES).view;
        let said = |id: &str| instances::read(&store, id).unwrap().run.turns.len();

        // No model: what is missing and where to add it, and no instance.
        assert_eq!(press("Count the lines"), Err("No model is kept, so a run has nothing to ask. Add one on the models page (Settings, then Models), then start the run again.".into()));
        assert!(instances::all(&store, &mut Vec::new()).is_empty());
        assert_eq!(call(&store, "start_run", json!({ "words": "Count the lines" })), Err(crate::board::NO_MODEL.into()));

        store.write_bytes("models/local.md", A_MODEL).unwrap();
        assert_eq!(press(" "), Err("Say what the run should do first.".into()));
        assert!(instances::all(&store, &mut Vec::new()).is_empty());
        assert_eq!(press("Count the lines"), Ok("helper-1: started, and told its first words".into()));
        assert_eq!(said("helper-1"), 1, "its first words are in its run");
        assert_eq!((view().page.as_deref(), view().instance.as_deref(), view().engine.as_deref()), (Some("home"), Some("helper-1"), Some("helper")));

        // The engine the home page shows is the one started.
        call(&store, "set_preferences", json!({ "engine": "builder" })).unwrap();
        assert_eq!(view().instance, None, "the builder has no run yet, so none is open");
        assert_eq!(press("Build it"), Ok("builder-2: started, and told its first words".into()));
        assert_eq!((view().instance.as_deref(), view().engine.as_deref()), (Some("builder-2"), Some("builder")));
        // Called by a model with no page named, the page shown stays.
        call(&store, "set_preferences", json!({ "page": "server" })).unwrap();
        assert_eq!(call(&store, "start_run", json!({ "words": "Hi", "engine": "helper" })), Ok("helper-3: started, and told its first words".into()));
        assert_eq!((view().page.as_deref(), view().instance.as_deref(), view().engine.as_deref()), (Some("server"), Some("helper-3"), Some("helper")));
        assert!(call(&store, "start_run", json!({ "words": "Hi", "engine": "nothing" })).unwrap_err().starts_with("nothing: not an engine"));
    }

    /// A press on a tile goes to its thing: a run opens on the home page
    /// with its engine shown, an engine opens the home page showing it
    /// with the newest of its runs open (or none), a page is opened, and
    /// what is written wrong is answered with how one is written.
    #[test]
    fn a_tile_leads_to_its_run_its_engine_or_its_page() {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", A_MODEL).unwrap();
        let view = || state::read_or_new::<Preferences>(&store, state::PREFERENCES).view;
        let shown = || (view().page.unwrap_or_default(), view().engine.unwrap_or_default(), view().instance.unwrap_or_default());
        let shows = |page: &str, engine: &str, instance: &str| (page.to_string(), engine.to_string(), instance.to_string());
        for engine in ["helper", "builder", "helper"] {
            call(&store, "start_instance", json!({ "engine": engine })).unwrap();
        }
        assert_eq!(call(&store, "go_to", json!({ "to": "run:builder-2" })).map(|said| said.starts_with("showing home")), Ok(true));
        assert_eq!(shown(), shows("home", "builder", "builder-2"));
        call(&store, "go_to", json!({ "to": "page:settings/models" })).unwrap();
        assert_eq!(shown(), shows("settings/models", "builder", "builder-2"));
        // Another engine: the newest of its runs is the open one.
        call(&store, "go_to", json!({ "to": "engine:helper" })).unwrap();
        assert_eq!(shown(), shows("home", "helper", "helper-3"));
        // The engine shown again: the run that is open stays.
        call(&store, "go_to", json!({ "to": "run:helper-1" })).unwrap();
        call(&store, "go_to", json!({ "to": "engine:helper" })).unwrap();
        assert_eq!(shown(), shows("home", "helper", "helper-1"));
        // The home page's own objects follow: the engine, and its runs.
        let loaded = state::load(&store, &[]);
        assert_eq!(&*loaded.data.records("home-engine")[0].words("name"), "helper");
        assert_eq!(loaded.data.records("engine-runs").iter().map(|run| (run.id.as_str(), run.some("open").is_some())).collect::<Vec<_>>(), [("helper-3", false), ("helper-1", true)]);
        assert_eq!(loaded.data.records("run-tiles").len(), 3, "the dashboard lists the runs of every engine");

        assert!(call(&store, "go_to", json!({ "to": "run:nothing-9" })).unwrap_err().contains("no instance by that id"));
        assert!(call(&store, "go_to", json!({ "to": "engine:nothing" })).unwrap_err().starts_with("nothing: not an engine there is (helper, builder, designer)"));
        assert!(call(&store, "go_to", json!({ "to": "page:nowhere" })).unwrap_err().starts_with("nowhere: not a page this app has"));
        assert!(call(&store, "go_to", json!({ "to": "somewhere" })).unwrap_err().starts_with("somewhere: say where to go as a kind and a name"));
        assert_eq!(shown(), shows("home", "helper", "helper-1"), "a refusal changes nothing");
    }

    /// The dashboard as shipped, on a state with nothing in it: every
    /// section whose list is empty says so in its own words, and none is
    /// drawn as an empty grid; what is always there is a tile.
    #[test]
    fn each_section_of_the_dashboard_with_nothing_to_show_says_so() {
        use dry_core::ui::{Element, Node};
        fn found(nodes: &[Node], empty: &mut Vec<String>, tiles: &mut Vec<String>, bare: &mut Vec<String>) {
            for node in nodes {
                match &node.element {
                    Element::Empty { title, .. } => empty.push(title.to_string()),
                    Element::Tile { name, .. } => tiles.push(name.to_string()),
                    Element::Grid { holds } => {
                        if holds.is_empty() {
                            bare.push(node.id.to_string());
                        }
                        found(holds, empty, tiles, bare);
                    }
                    Element::Card { holds, .. } | Element::Row { holds } => found(holds, empty, tiles, bare),
                    Element::Columns { holds } => holds.iter().for_each(|part| found(&part.holds, empty, tiles, bare)),
                    _ => {}
                }
            }
        }
        let store = Database::in_memory();
        let loaded = state::load(&store, &[]);
        let (mut empty, mut tiles, mut bare) = (Vec::new(), Vec::new(), Vec::new());
        found(&loaded.ui.page("dashboard").unwrap().fill(&loaded.data).nodes, &mut empty, &mut tiles, &mut bare);
        assert_eq!(empty, ["Nothing that runs needs you", "None yet"]);
        assert_eq!(bare, Vec::<String>::new(), "a grid with no tile and no words for it");
        // The three figures, and the app's four.
        assert_eq!(tiles, ["0", "0", "0", "Theme", "Font", "Pet", "State"]);
        // And the home page: its engine's tiles, and no run yet.
        let (mut empty, mut tiles, mut bare) = (Vec::new(), Vec::new(), Vec::new());
        found(&loaded.ui.page("home").unwrap().fill(&loaded.data).nodes, &mut empty, &mut tiles, &mut bare);
        assert_eq!((empty, tiles, bare), (vec!["No run yet".to_string(), "Nothing was changed yet".to_string(), "No run is open".to_string(), "No artifact yet".to_string()], vec!["helper".to_string(), "builder".to_string(), "designer".to_string()], Vec::new()));
    }

    /// A new object, a component that shows one and a page that puts the two
    /// together, all while the app runs: no build. What is kept of the new
    /// object is checked, shown, changed and removed as a shipped one is.
    #[test]
    fn an_object_a_component_and_a_page_are_made_while_it_runs() {
        let root = std::env::temp_dir().join(format!("dry-made-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            let save = |kind: &str, name: &str, text: &str| call(store, "save_ui", json!({ "kind": kind, "name": name, "text": text }));
            let page = "## content\n- note-card: notes\n  - empty: No notes yet\n- form: notes\n";
            // Bottom up: a page names only what is there.
            assert!(save("page", "notes", page).unwrap_err().contains("`note-card`: not an element"));
            assert_eq!(save("object", "notes", "Notes.\n\n## data\n- title: text\n- due: text, optional\n"), Ok("added object notes".into()));
            assert_eq!(save("component", "note-card", "One note.\n\n## layout\n- card: {title}\n  - label: {due}\n  - form\n"), Ok("added component note-card".into()));
            assert_eq!(save("page", "notes", page), Ok("added page notes: it shows in the page list".into()));
            assert_eq!(save("thing", "a", "").unwrap_err(), "thing: not a kind of the UI (object, component, page, pet)");

            // Kept and shown as a shipped object's records are.
            let data = |arguments: Value| call(store, "save_data", arguments);
            assert_eq!(data(json!({ "place": "notes", "values": { "title": "Buy milk" } })), Ok("notes-1: kept".into()));
            assert_eq!(data(json!({ "place": "notes", "values": { "due": "Today" } })), Err("notes: the title is missing".into()));
            let loaded = state::load(store, &[]);
            assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
            assert_eq!(loaded.data.records("notes").len(), 1);
            let nodes = loaded.ui.page("notes").unwrap().fill(&loaded.data).nodes;
            assert!(nodes[0].id.starts_with("notes/content/1/notes-1/"), "{nodes:?}");

            // Taking `due` away breaks the page that shows the component with it.
            let said = save("object", "notes", "Notes.\n\n## data\n- title: text\n").unwrap();
            assert!(said.contains("- data: due: text, optional") && said.contains("cannot be kept"), "{said}");
            assert!(said.contains("pages/notes.md, line 2: note-card cannot show notes: components/note-card.md, line 5: {due}: notes has only title"), "{said}");
            assert!(call(store, "confirm_ui", json!({ "kind": "object", "name": "notes" })).unwrap_err().starts_with("notes: not kept: it breaks"));
            assert_eq!(call(store, "discard_ui", json!({ "kind": "object", "name": "notes" })), Ok("notes: the change was dropped".into()));

            // A change to the component alone is kept when confirmed.
            assert!(save("component", "note-card", "One note.\n\n## layout\n- card: {title}\n").unwrap().contains("- layout: label: {due}"));
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "component", "name": "note-card" })), Ok("note-card: changed".into()));
            assert_eq!(data(json!({ "place": "notes", "id": "notes-1" })), Ok("notes-1: removed".into()));

            // Taken away top down: what something still names stays.
            let confirm = |kind: &str, name: &str| call(store, "confirm_ui", json!({ "kind": kind, "name": name }));
            assert!(save("object", "notes", "").unwrap().contains("it breaks:"));
            assert!(confirm("object", "notes").is_err());
            assert_eq!(save("page", "gone", ""), Err("gone: there is no page by that name to take away".into()));
            assert!(save("page", "notes", "").unwrap().contains("- content: note-card: notes"));
            assert!(state::ui(store, &mut Vec::new()).page("notes").is_ok(), "it waits");
            assert_eq!(confirm("page", "notes"), Ok("notes: taken away".into()));
            assert_eq!(confirm("object", "notes"), Ok("notes: taken away".into()));
            let mut notes = Vec::new();
            let ui = state::ui(store, &mut notes);
            assert!(notes.is_empty() && ui.page("notes").is_err() && ui.place("notes").is_err(), "{notes:?}");
        }
        // Copied between the stores with the rest.
        let copy = Database::in_memory();
        state::copy(&files, &copy).unwrap();
        let copied = state::read_text(&copy, &state::ui_file("components", "note-card")).unwrap();
        assert_eq!(copied.as_deref(), Some("One note.\n\n## layout\n- card: {title}\n"));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A page names routes to the app's tools; a button on it, on another
    /// page, or anyone, calls one by `page/route`. A change that takes away
    /// a route another page calls waits, and cannot be kept.
    #[test]
    fn a_page_names_routes_others_call() {
        let store = Database::in_memory();
        let save = |name: &str, text: &str| call(&store, "save_ui", json!({ "kind": "page", "name": name, "text": text }));
        let notes = "## api\n- add-project: save-data\n  - place: projects\n\n## content\n- button: Add\n  - call: notes/add-project\n    - values\n      - title: Pressed\n";
        assert_eq!(save("notes", notes), Ok("added page notes: it shows in the page list".into()));
        let titles = || state::load(&store, &[]).data.records("projects").iter().map(|record| record.words("title").to_string()).collect::<Vec<_>>();

        // Anyone calls the route: the tool, with what the route fixes.
        assert!(call(&store, "notes/add-project", json!({ "values": { "title": "From the route" } })).is_ok());
        assert_eq!(titles().last().unwrap(), "From the route");
        assert_eq!(call(&store, "notes/add-project", json!({ "place": "themes" })), Err("notes/add-project: `place` is fixed by the route".into()));
        assert_eq!(call(&store, "notes/nothing", json!({})), Err("notes/nothing: not a route notes names (add_project)".into()));
        assert_eq!(call(&store, "nowhere/add", json!({})), Err("nowhere: not a page this app has".into()));
        // The button's call, as a press sends it.
        let ui = state::ui(&store, &mut Vec::new());
        assert!(ui.calls().iter().any(|(file, call)| file == "pages/notes.md" && &*call.tool == "notes/add_project"));

        // Another page calls it.
        assert!(save("board", "## content\n- button: Quick\n  - call: notes/add-project\n    - values\n      - title: Quick\n").is_ok());
        // What a page cannot do.
        let wrong = |text: &str| save("other", text).unwrap_err();
        assert_eq!(wrong("## api\n- a: no-such-tool\n## content\n- label: A\n"), "pages/other.md: api a: no_such_tool: no tool by that name");
        assert!(wrong("## api\n- a: save-data\n  - colour: red\n## content\n- label: A\n").starts_with("pages/other.md: api a: save_data takes no `colour`"));
        assert_eq!(wrong("## content\n- button: A\n  - call: notes/gone\n"), "pages/other.md: a call to notes/gone: not a route notes names (add_project)");
        assert_eq!(wrong("## content\n- button: A\n  - call: no-tool\n"), "pages/other.md: a call to no_tool: no tool by that name");
        assert_eq!(wrong("## content\n- button: A\n  - call: notes/add-project\n    - place: themes\n"), "pages/other.md: a call to notes/add_project: `place` is fixed by the route");

        // Taking the route away breaks board: the change waits, and is not kept.
        let said = save("notes", "## content\n- label: Notes\n").unwrap();
        assert!(said.contains("cannot be kept") && said.contains("pages/board.md: a call to notes/add_project: not a route notes names ()"), "{said}");
        assert!(call(&store, "confirm_ui", json!({ "kind": "page", "name": "notes" })).unwrap_err().contains("pages/board.md"));
        assert_eq!(call(&store, "discard_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: the change was dropped".into()));
        // A change that keeps the route is kept.
        let said = save("notes", &format!("{notes}- label: More\n")).unwrap();
        assert!(said.ends_with("+ content: label: More"), "{said}");
        assert_eq!(call(&store, "confirm_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: changed".into()));
    }

    /// Files that refuse to keep a document, to see a save fail part-way.
    struct RefusesDocuments(Files);

    impl Store for RefusesDocuments {
        fn all(&self) -> Vec<crate::store::Entry> {
            self.0.all()
        }
        fn read(&self, name: &str) -> Option<Found> {
            self.0.read(name)
        }
        fn write(&self, name: &str, _: Option<&str>, _: &Value, _: &Value) -> Result<(), String> {
            Err(format!("{name}: the disk refused"))
        }
        fn names(&self, folder: &str) -> Vec<String> {
            self.0.names(folder)
        }
        fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
            self.0.read_bytes(name)
        }
        fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
            self.0.write_bytes(name, bytes)
        }
        fn remove(&self, name: &str) -> Result<(), String> {
            self.0.remove(name)
        }
        fn remove_bytes(&self, name: &str) -> Result<(), String> {
            self.0.remove_bytes(name)
        }
        fn files(&self, folder: &str) -> Vec<String> {
            self.0.files(folder)
        }
    }

    /// A real picture's bytes, `width` × `height`, in base64, as a save takes them.
    fn png_in_base64(width: u32, height: u32) -> String {
        let mut bytes = Vec::new();
        image::RgbaImage::new(width, height).write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png).unwrap();
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn each_network_tool_answers_on_an_empty_store() {
        let store = Database::in_memory();
        let call = |name: &str, arguments: Value| super::call(&store, name, arguments);
        assert_eq!(call("serve", json!({ "on": "maybe" })), Err("\"maybe\": the answer is yes or no".into()));
        assert_eq!(call("allow_starting", json!({ "answer": "yes" })), Ok("paired devices may start instances".into()));
        assert_eq!(call("allow_seeing_sessions", json!({ "answer": "yes" })), Ok("paired devices may see the sessions here, and what each program writes".into()));
        assert_eq!(call("allow_typing", json!({ "answer": "no" })), Ok("only this machine types into the sessions here".into()));
        assert_eq!(call("allow_opening_sessions", json!({ "answer": "perhaps" })), Err("\"perhaps\": the answer is yes or no".into()));
        assert_eq!(call("pair_device", json!({ "open": "no" })), Ok("no pairing code is open".into()));
        assert_eq!(call("forget_device", json!({ "id": "d1" })), Err("d1: no paired device by that id".into()));
        assert_eq!(call("disconnect", json!({})), Ok("not connected to a server".into()));
        assert!(call("pair_with_server", json!({ "code": "ABC234" })).unwrap_err().starts_with("Look at a server by its address first"));
        assert!(call("look_at_server", json!({ "address": "no port" })).unwrap_err().starts_with("\"no port\": write the address"));
        assert!(call("connect_by_link", json!({ "link": "not a link" })).unwrap_err().starts_with("\"not a link\": "));
        assert_eq!(call("answer_instance", json!({ "id": "helper-1", "answer": "yes", "call": "call-1" })), Err("helper-1: no instance by that id".into()));
        assert_eq!(call("serve", json!({ "on": "yes" })), Ok("the server is to listen on port 8443".into()), "kept for the window to start");
    }

    #[test]
    fn pair_device_opens_an_ordinary_code_or_one_for_a_remote_control_and_grant_device_takes_a_grant_by_its_word() {
        use dry_core::remote::Grant;
        let store = Database::in_memory();
        let call = |name: &str, arguments: Value| super::call(&store, name, arguments);
        let wished = || network::wish(&store).map(|wish| (wish.on, wish.pairing.is_some(), wish.pairing_as, wish.pairing_by_name)).unwrap();
        // As it always was: no grant, by the address.
        assert_eq!(call("pair_device", json!({ "open": "yes" })), Ok("the server is to listen, and show a pairing code".into()));
        assert_eq!(wished(), (true, true, None, false));
        // For a remote control: the grant is kept with the wish, and the
        // link names this machine unless the address is asked for.
        let said = call("pair_device", json!({ "open": "yes", "as": "watch" })).unwrap();
        assert_eq!(said, "a code for a remote control is to be shown: the phone that scans it is let in so that it may watch, and changes nothing");
        assert_eq!(wished(), (true, true, Some(Grant::Watch), true));
        assert!(call("pair_device", json!({ "open": "yes", "as": "control", "by": "address" })).unwrap().ends_with("it may see and type, as you"));
        assert_eq!(wished(), (true, true, Some(Grant::Control), false));
        assert_eq!(call("pair_device", json!({ "open": "yes", "as": "control", "by": "name" })).map(|_| wished().3), Ok(true));
        // An ordinary code after it carries no grant; closing takes it away too.
        call("pair_device", json!({ "open": "yes" })).unwrap();
        assert_eq!(wished(), (true, true, None, false));
        call("pair_device", json!({ "open": "yes", "as": "control" })).unwrap();
        assert_eq!(call("pair_device", json!({ "open": "no" })), Ok("no pairing code is open".into()));
        assert_eq!(wished(), (true, false, None, false));
        // From an off server it says that the machine will listen.
        network::switch(&store, false).unwrap();
        assert!(call("pair_device", json!({ "open": "yes", "as": "watch" })).unwrap().starts_with("the server is to listen on your home network, and a code for a remote control is to be shown"));

        // What is no grant, and what does not go together, is refused, and nothing is kept of it.
        let before = wished();
        assert_eq!(call("pair_device", json!({ "open": "yes", "as": "admin" })), Err("\"admin\": a grant is watch or control".into()));
        assert_eq!(call("pair_device", json!({ "open": "yes", "as": "" })), Err("\"\": a grant is watch or control".into()));
        assert_eq!(call("pair_device", json!({ "open": "yes", "as": "watch", "by": "post" })), Err("\"post\": the link names this machine by name or by address".into()));
        assert!(call("pair_device", json!({ "open": "no", "as": "watch" })).unwrap_err().starts_with("as: a grant is given to a code that is opened"));
        assert!(call("pair_device", json!({ "open": "yes", "by": "name" })).unwrap_err().starts_with("by: only a code for a remote control"));
        assert!(call("pair_device", json!({ "open": "yes", "grant": "control" })).unwrap_err().starts_with("pair_device: unknown field `grant`"));
        assert_eq!(wished(), before);

        assert_eq!(call("grant_device", json!({ "id": "d1", "grant": "control" })), Err("d1: no paired device by that id".into()));
        assert_eq!(call("grant_device", json!({ "id": "d1", "grant": "all" })), Err("\"all\": a grant is watch or control".into()));
        assert!(call("grant_device", json!({ "id": "d1" })).unwrap_err().starts_with("grant_device: missing field `grant`"));
        // The tool takes `as`, by that name, though it is a word of the language it is written in.
        let takes: Vec<String> = shapes().into_iter().find(|tool| tool.name == "pair_device").unwrap().takes;
        assert_eq!(takes, ["open", "as", "by"]);
    }

    #[test]
    fn a_theme_made_here_is_removed_with_its_pictures_unless_it_is_shown_or_shipped() {
        let root = std::env::temp_dir().join(format!("dry-remove-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            let call = |name: &str, arguments: Value| super::call(store, name, arguments);
            call("save_theme", json!({ "name": "Deep Ocean" })).unwrap();
            store.write_bytes("themes/deep-ocean/sea.png", b"sea").unwrap();
            call("set_preferences", json!({ "theme": "Deep Ocean" })).unwrap();
            assert_eq!(call("remove_theme", json!({ "theme": "deep ocean" })), Err("Deep Ocean: the theme shown now; show another first, then remove it".into()));
            call("set_preferences", json!({ "theme": "Default" })).unwrap();
            assert_eq!(call("remove_theme", json!({ "theme": "deep ocean" })), Ok("Deep Ocean: removed".into()));
            assert!(state::read_theme(store, "deep-ocean").is_none());
            assert!(store.files("themes/deep-ocean").is_empty());
            assert_eq!(call("remove_theme", json!({ "theme": "Deep Ocean" })), Err("Deep Ocean: no theme by that name".into()));
            assert_eq!(call("remove_theme", json!({ "theme": "Terminal" })), Err("Terminal: a theme the app ships; it stays".into()));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_tool_is_described_and_called_by_its_name() {
        let tools = list();
        let names: Vec<_> = tools.iter().map(|tool| tool.name).collect();
        assert_eq!(
            names,
            [
                "add_command_model",
                "allow_answering",
                "allow_machine_network",
                "allow_opening_sessions",
                "allow_seeing_sessions",
                "allow_starting",
                "allow_typing",
                "answer_instance",
                "attach_session",
                "change_model",
                "close_tab",
                "confirm_ui",
                "connect_by_link",
                "delete_machine_disk",
                "discard_ui",
                "disconnect",
                "far_sessions",
                "fetch_web_client",
                "focus_pane",
                "forget_device",
                "go_to",
                "grant_device",
                "keep_model",
                "list_components",
                "list_mcp",
                "look_at_models",
                "look_at_server",
                "move_tab",
                "only_this_pane",
                "open_in_workspace",
                "open_next_waiting",
                "open_palette",
                "open_running",
                "pair_device",
                "pair_with_server",
                "place_component",
                "read_session",
                "remove_session",
                "remove_theme",
                "reset_page",
                "resize_pane",
                "retry_instance",
                "save_data",
                "save_keys",
                "save_model",
                "save_theme",
                "save_ui",
                "say_to_instance",
                "serve",
                "set_preferences",
                "set_wallpaper",
                "share_theme",
                "share_ui",
                "shorten_instance",
                "show_tab",
                "split_pane",
                "start_instance",
                "start_run",
                "start_session",
                "stop_instance",
                "stop_kernel",
                "stop_session",
                "web_client",
            ]
        );
        for tool in &tools {
            assert!(!tool.description.is_empty(), "{}: no description", tool.name);
            assert!(!tool.description.contains('\n'), "{}: a line break inside a sentence", tool.name);
            assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
            for (argument, schema) in tool.input_schema["properties"].as_object().into_iter().flatten() {
                assert!(schema["description"].is_string(), "{}: {argument} has no description", tool.name);
            }
            // Called with an argument it does not take, a tool refuses it: it was found.
            let refusal = call(&Files::new(Path::new("unused")), tool.name, json!({ "nope": 0 })).unwrap_err();
            assert!(refusal.starts_with(&format!("{}: unknown field `nope`", tool.name)), "{refusal}");
        }
    }

    /// A press on a line of the list of what runs: the workspace, with
    /// what the line names as a tab of its focused pane, shown, in one
    /// call; and it is the one its own page has open. Every line the list
    /// shows is pressed, as the frame's own calls give them.
    #[test]
    fn pressing_a_line_of_what_runs_opens_its_page_with_it_open() {
        let store = Database::in_memory();
        let call = |name: &str, arguments: Value| super::call(&store, name, arguments);
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        call("start_instance", json!({})).unwrap();
        call("start_session", json!({ "kind": "shell" })).unwrap();
        call("set_preferences", json!({ "page": "home" })).unwrap();
        let shows = || {
            let preferences: Preferences = state::read_or_new(&store, state::PREFERENCES);
            (preferences.view.page.unwrap_or_default(), preferences.view.instance, preferences.view.session)
        };
        // The lines marked as open: those whose record names the page shown.
        let open = |loaded: &state::Loaded| -> Vec<String> { loaded.data.records("running").iter().filter(|one| *one.words("open") == *shows().0).map(|one| one.id.clone()).collect() };

        let loaded = state::load(&store, &[]);
        let listed: Vec<&str> = loaded.data.records("running").iter().map(|one| one.id.as_str()).collect();
        assert_eq!(listed, ["shell-1", "helper-1"], "the session's program is being started; the instance waits for words");
        assert!(open(&loaded).is_empty(), "on home, no line is the open one");
        // What the frame's lines call, with these records in them.
        let presses: Vec<(String, dry_core::ui::Call)> = loaded.ui.presses(&loaded.data).into_iter().filter(|(_, made)| &*made.tool == "open_running").collect();
        assert_eq!(presses.len(), 2, "{presses:?}");
        let given = |made: &dry_core::ui::Call| -> Value { made.with.iter().map(|(name, given)| (name.to_string(), match given { Given::Words(words) => Value::from(&**words), _ => Value::Null })).collect() };
        let press = |id: &str| {
            let (_, made) = presses.iter().find(|(_, made)| given(made)["id"] == *id).unwrap_or_else(|| panic!("no line for {id}"));
            call(&made.tool, given(made))
        };

        // The session was a tab of the workspace from its start.
        let panes = || crate::workspace::said(&crate::workspace::act::layout(&store, &Kept::new(&store)));
        assert_eq!(panes(), "*[session:shell-1]");
        assert_eq!(press("helper-1").map(|said| said.starts_with("showing workspace")), Ok(true));
        assert_eq!(shows(), ("workspace".to_string(), Some("helper-1".to_string()), Some("shell-1".to_string())));
        assert_eq!(panes(), "*session:shell-1 [instance:helper-1]");
        // On its own page it is the open one, as it always was.
        call("set_preferences", json!({ "page": "instance" })).unwrap();
        assert_eq!(open(&state::load(&store, &[])), ["helper-1"]);

        // One that is a tab already is shown where it is, not opened twice.
        assert_eq!(press("shell-1").map(|said| said.starts_with("showing workspace")), Ok(true));
        assert_eq!(shows().0, "workspace");
        assert_eq!(panes(), "*[session:shell-1] instance:helper-1");
        call("set_preferences", json!({ "page": "server" })).unwrap();
        assert_eq!(open(&state::load(&store, &[])), ["shell-1"]);

        // An id of nothing that runs is refused, and nothing changes.
        assert_eq!(call("open_running", json!({ "id": "helper-9" })), Err("helper-9: nothing that runs has that id (an instance's, e.g. helper-1, or a session's, e.g. shell-1)".into()));
        assert_eq!(shows().0, "server");
    }

    /// A record kept is shown beside those that ship, changed by its id,
    /// and gone when removed; a wrong one changes nothing.
    #[test]
    fn a_record_kept_is_shown_until_it_is_removed() {
        let store = Database::in_memory();
        let titles = || state::load(&store, &[]).data.records("projects").iter().map(|record| record.words("title").to_string()).collect::<Vec<_>>();
        let save = |arguments: Value| call(&store, "save_data", arguments);
        let shipped = titles();
        assert_eq!(save(json!({ "place": "projects", "values": { "title": " Mine ", "about": "" } })), Ok("projects-1: kept".into()));
        assert_eq!(titles(), [shipped.clone(), vec!["Mine".to_string()]].concat());
        assert_eq!(save(json!({ "place": "projects", "id": "projects-1", "values": { "title": "Ours" } })), Ok("projects-1: changed".into()));
        assert_eq!(save(json!({ "place": "projects", "values": { "title": "" } })), Err("projects: the title is missing".into()));
        assert_eq!(save(json!({ "place": "nowhere", "values": {} })), Err("nowhere: not an object this app has (app-tiles, app, artifacts, asked-model, changed, command-model, connect, connection, counts, device-tiles, devices, ended-sessions, engine-runs, engine-tiles, engines, failure-tiles, far-server, far-sessions, found-models, home-engine, instance, instances, kernels, keys, languages, looked, machine-tiles, model-address, model-tiles, model-warning, model, models, new-instance, new-run, notices, pages, pairing, palette, pane-empty, pane-tabs, panes, pets, preferences, projects, question, reactions, remote-code, remote-phone, remote, run-tiles, running, server, session-kinds, session-place, session-tiles, session, sessions, starting, state, status, summary, themes, tokens, turns, variations, waiting)".into()));
        assert_eq!(save(json!({ "place": "app", "values": { "theme": "Mine" } })), Err("app: the app fills it while it runs; nothing is saved there".into()));
        assert_eq!(titles().last().unwrap(), "Ours");
        assert_eq!(save(json!({ "place": "projects", "id": "projects-1" })), Ok("projects-1: removed".into()));
        assert_eq!(titles(), shipped);

        // One that ships goes too, and stays gone when read from a file.
        let root = std::env::temp_dir().join(format!("dry-removed-{}", std::process::id()));
        let files = Files::new(&root);
        for store in [&files as &dyn Store, &store] {
            let remove = || call(store, "save_data", json!({ "place": "projects", "id": "dry" }));
            let before = state::load(store, &[]).data.records("projects").len();
            let said = (remove(), state::load(store, &[]), remove());
            assert_eq!(said.0, Ok("dry: removed".into()));
            assert_eq!((said.1.data.records("projects").len(), said.1.notes), (before - 1, Vec::new()));
            assert_eq!(said.2, Err("dry: no such record in projects".into()));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The instance tools, as the pages' buttons and an agent call them:
    /// start one, open it, tell it something, answer its question, stop it.
    /// Each change is kept in the store, and `load` shows it.
    #[test]
    fn the_instance_tools_start_say_answer_and_stop_through_the_store() {
        use dry_core::engine::Heard;
        let store = Database::in_memory();
        let call = |name: &str, arguments: Value| call(&store, name, arguments);
        let shown = |place: &str, value: &str| {
            let loaded = state::load(&store, &[]);
            loaded.data.records(place).iter().map(|record| record.words(value).to_string()).collect::<Vec<_>>()
        };

        // With no model file it is kept all the same, and says what to make.
        let said = call("start_instance", json!({})).unwrap();
        assert!(said.starts_with("helper-1: kept, but it cannot start: No model to ask: fill in A model to ask on the models page (Settings, then Models)"), "{said}");
        assert!(call("say_to_instance", json!({ "id": "helper-1", "words": "Hi" })).unwrap_err().starts_with("helper-1 cannot start"));
        assert_eq!(call("stop_instance", json!({ "id": "helper-1" })), Ok("helper-1: it never started, so there is nothing to stop".into()));
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        assert_eq!(call("retry_instance", json!({ "id": "helper-1" })), Ok("helper-1: trying again".into()));

        // Opened, and told something: the page shows its run, and that it asks the model.
        assert_eq!(call("set_preferences", json!({ "page": "instance", "instance": "helper-1" })).map(|said| said.starts_with("showing instance")), Ok(true));
        assert_eq!(call("say_to_instance", json!({ "id": "helper-1", "words": "List the folder" })), Ok("helper-1: said".into()));
        assert_eq!(shown("instances", "doing"), ["Asking the model"]);
        assert_eq!(shown("instance", "stop"), ["Stop"]);
        assert_eq!(shown("turns", "said"), ["List the folder"]);
        assert_eq!(state::load(&store, &[]).instances.len(), 1);
        assert_eq!(call("stop_instance", json!({ "id": "helper-1" })), Ok("helper-1: stopped".into()));
        assert_eq!(shown("instance", "doing"), ["Stopped"]);
        assert_eq!(shown("instance", "stop"), [""]);

        // One whose host offers a terminal that asks first: the model asks
        // for a command, the page asks the person, and the answer is kept.
        // The desktop offers a terminal that asks first (`host::offered`).
        let id = instances::start(&store, instances::ENGINE, None, &crate::host::offered()).unwrap().instance.id;
        call("say_to_instance", json!({ "id": id, "words": "Count the lines" })).unwrap();
        let asked = instances::read(&store, &id).unwrap().want().unwrap();
        let count = json!({ "id": "a", "type": "function", "function": { "name": "terminal", "arguments": "{\"command\":\"wc -l notes.txt\"}" } });
        let wants = json!({ "choices": [{ "message": { "content": "", "tool_calls": [count] } }] });
        instances::heard(&store, &id, &asked, Ok(Heard::Replied { status: 200, body: wants.to_string() })).unwrap();
        call("set_preferences", json!({ "instance": id })).unwrap();
        assert_eq!(shown("question", "asks"), ["terminal\n{\n  \"command\": \"wc -l notes.txt\"\n}"]);
        assert_eq!(call("answer_instance", json!({ "id": id, "answer": "maybe", "call": "a" })), Err("\"maybe\": the answer is yes or no".into()));
        assert!(call("answer_instance", json!({ "id": id, "answer": "yes" })).is_err(), "answer_instance without the call id is refused");
        assert_eq!(call("answer_instance", json!({ "id": id, "answer": "yes", "call": "a" })), Ok(format!("{id}: it may run")));
        assert!(shown("question", "asks").is_empty());
        assert_eq!(shown("instance", "doing"), ["Running terminal"]);

        // A wrong id changes nothing.
        assert_eq!(call("stop_instance", json!({ "id": "helper-9" })), Err("helper-9: no instance by that id".into()));
        // An endpoint file is checked before it is kept.
        assert!(call("save_model", json!({ "name": "far", "text": "## endpoint\n- api: telepathy\n" })).is_err());
        assert!(call("save_model", json!({ "name": "../far", "text": "" })).unwrap_err().contains("an endpoint is named as its file is"));
        let model = "## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small";
        assert_eq!(call("save_model", json!({ "name": "far", "text": model })).map(|said| said.starts_with("models/far.md: kept")), Ok(true));
        assert_eq!(store.read_bytes("models/far.md").unwrap(), Some(model.as_bytes().to_vec()));
        assert_eq!(call("set_preferences", json!({ "instance": "helper-9" })), Err("helper-9: no instance by that id".into()));
        assert_eq!(shown("instances", "name"), ["helper 1", "helper 2"]);
    }

    /// A shipped pet, shared and saved under another name, is there to pick,
    /// and shares the same again; a broken one is refused, line by line.
    #[test]
    fn a_pet_is_shared_saved_and_picked() {
        let store = Database::in_memory();
        let call = |name: &str, arguments: Value| call(&store, name, arguments);
        for (name, text) in pet::SHIPPED_PETS {
            let mut share: Value = serde_json::from_str(&call("share_ui", json!({ "kind": "pet", "name": name })).unwrap()).unwrap();
            assert_eq!(share["text"], json!(text));
            let copy = format!("my-{name}");
            share["name"] = json!(copy);
            assert_eq!(call("save_ui", share.clone()).unwrap(), format!("added pet {copy}: set_preferences picks it"));
            assert_eq!(serde_json::from_str::<Value>(&call("share_ui", json!({ "kind": "pet", "name": copy })).unwrap()).unwrap(), share);
            call("set_preferences", json!({ "pet": copy })).unwrap();
            let loaded = state::load(&store, &[]);
            assert_eq!(loaded.pet, state::pet(&store, name).unwrap());
            assert_eq!(loaded.data.records("preferences")[0].words("pet").to_string(), copy);
        }
        assert_eq!(state::pet_names(&store), ["cat", "cloud", "domino", "journey", "midnight", "patch", "my-cat", "my-cloud", "my-domino", "my-journey", "my-midnight", "my-patch", "none"]);
        // A change waits, as a page's does.
        let slow = pet::shipped("cat").unwrap().replace("speed: 520", "speed: 100");
        assert_eq!(
            call("save_ui", json!({ "kind": "pet", "name": "my-cat", "text": slow })).unwrap(),
            "my-cat: this change waits; confirm_ui keeps it, discard_ui drops it\nno longer: - speed: 520\nnow: - speed: 100"
        );
        call("confirm_ui", json!({ "kind": "pet", "name": "my-cat" })).unwrap();
        assert_ne!(state::pet(&store, "my-cat").unwrap(), state::pet(&store, "cat").unwrap());

        assert_eq!(call("set_preferences", json!({ "pet": "dog" })).unwrap_err(), "dog: no pet by that name (cat, cloud, domino, journey, midnight, patch, my-cat, my-cloud, my-domino, my-journey, my-midnight, my-patch, none)");
        assert_eq!(call("save_ui", json!({ "kind": "pet", "name": "cat", "text": slow })).unwrap_err(), "cat: a pet the app ships; another name");
        let wrong = call("save_ui", json!({ "kind": "pet", "name": "bad", "text": slow.replace("speed: 100", "speed: fast") })).unwrap_err();
        assert!(wrong.starts_with("pets/bad.md, line ") && wrong.ends_with("`speed`: a number from 40 to 2000"), "{wrong}");
        call("set_preferences", json!({ "pet": "none" })).unwrap();
        assert_eq!(state::load(&store, &[]).pet, None);
    }

    /// Every theme the app ships, shared and saved again under another name,
    /// in files and in a database, reads back the same values and pictures,
    /// and shares the same again. A database's share, saved into files, is
    /// kept as theme.md.
    #[test]
    fn every_shipped_theme_shared_and_saved_again_reads_back_the_same() {
        let root = std::env::temp_dir().join(format!("dry-again-{}", std::process::id()));
        let files = Files::new(&root);
        let database = Database::in_memory();
        let without_format = |mut share: Value| {
            share.as_object_mut().expect("a share is an object").remove("format");
            share
        };
        for shipped in Theme::built_in() {
            let mut share: Value = serde_json::from_str(&call(&files, "share_theme", json!({ "theme": shipped.name })).unwrap()).unwrap();
            let name = format!("{} again", shipped.name);
            share["name"] = json!(name);
            for store in [&files as &dyn Store, &database] {
                assert_eq!(call(store, "save_theme", share.clone()).unwrap(), format!("{name}: made"));
                let folder = folder_for(&name).unwrap();
                let (made, _) = state::read_theme(store, &folder).unwrap();
                assert_eq!((made.name.as_str(), made.notes.len()), (name.as_str(), 0));
                assert_eq!(values_of(&made), values_of(&shipped), "{name}");
                for &(file, bytes) in dry_core::shipped_pictures(&shipped.name) {
                    assert_eq!(store.read_bytes(&format!("themes/{folder}/{file}")).unwrap().as_deref(), Some(bytes), "{name}: {file}");
                }
                let again: Value = serde_json::from_str(&call(store, "share_theme", json!({ "theme": name })).unwrap()).unwrap();
                assert_eq!(without_format(again), without_format(share.clone()), "{name}");
            }
        }
        let mut moved: Value = serde_json::from_str(&call(&database, "share_theme", json!({ "theme": "Cat again" })).unwrap()).unwrap();
        assert!(moved.get("format").is_none());
        moved["name"] = json!("Cat moved");
        call(&files, "save_theme", moved).unwrap();
        assert!(root.join("themes/cat-moved/theme.md").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_name_gives_its_folder() {
        assert_eq!(folder_for("Deep Ocean").unwrap(), "deep-ocean");
        assert_eq!(folder_for("  Hi -- there! 2 ").unwrap(), "hi-there-2");
        assert_eq!(folder_for("../../etc").unwrap(), "etc");
        assert_eq!(folder_for("Café").unwrap(), "caf");
    }

    /// Theirs is not put on, painted over or thrown away because a wallpaper was picked elsewhere.
    #[test]
    fn a_wallpaper_picked_on_a_shipped_theme_leaves_the_persons_own_as_it_is() {
        let store = crate::store::Database::in_memory();
        let wears = |theme: &str, picture: &str| {
            call(&store, "set_preferences", json!({ "theme": theme })).unwrap();
            call(&store, "set_wallpaper", json!({ "picture": picture })).unwrap();
            let preferences: Preferences = state::read_or_new(&store, state::PREFERENCES);
            preferences.look.theme.unwrap()
        };
        let shared = |theme: &str| call(&store, "share_theme", json!({ "theme": theme })).unwrap();
        // One the app draws gives way to another, in the same copy.
        assert_eq!((wears("Default", "dawn"), wears("Default", "hills")), ("My Default".to_string(), "My Default".to_string()));

        let photo = format!("data:image/png;base64,{}", png_in_base64(3, 2));
        assert_eq!(wears("My Default", &photo), "My Default");
        let mine = shared("My Default");
        assert_eq!((wears("Default", "hills"), wears("Default", "dots")), ("My Default 2".to_string(), "My Default 2".to_string()));
        assert_eq!(shared("My Default"), mine, "their photo is still there");

        call(&store, "save_theme", json!({ "name": "My Default 2", "values": [{ "variation": "light", "token": "color-accent", "value": "#FF0000" }] })).unwrap();
        assert_eq!(wears("Default", "dawn"), "My Default 3");
        // Worn itself, it is the one that changes.
        assert_eq!(wears("My Default 2", "dawn"), "My Default 2");
    }

    #[test]
    fn save_theme_makes_then_changes_and_keeps_only_named_pictures() {
        let root = std::env::temp_dir().join(format!("dry-save-{}", std::process::id()));
        let store = Files::new(&root);
        let save = |arguments: Value| call(&store, "save_theme", arguments);
        let sea = png_in_base64(2, 2);
        let accent = json!({ "variation": "dark", "token": "color-accent", "value": "#112233" });
        let picture = |value: &str| json!({ "variation": "dark", "token": "picture-background", "value": value });

        assert_eq!(save(json!({ "name": "Ocean", "format": "toml", "values": [accent] })), Ok("Ocean: made".to_string()));
        assert_eq!(save(json!({ "name": "Ocean", "values": [picture("sea")], "pictures": { "sea.png": sea } })), Ok("Ocean: saved".to_string()));
        assert_eq!(store.files("themes/ocean"), ["sea.png"]);
        save(json!({ "name": "Ocean", "pictures": { "sea.jpg": sea } })).unwrap();
        assert_eq!(store.files("themes/ocean"), ["sea.jpg"]);
        save(json!({ "name": "Ocean", "values": [picture("none")] })).unwrap();
        assert!(store.files("themes/ocean").is_empty());
        let (ocean, format) = state::read_theme(&store, "ocean").unwrap();
        assert_eq!(format.as_deref(), Some("toml"));
        assert_eq!(ocean.value(dry_core::id::COLOR_ACCENT.0, 1).setting.to_text(), "#112233");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_save_that_fails_part_way_leaves_the_old_theme_whole() {
        let root = std::env::temp_dir().join(format!("dry-part-way-{}", std::process::id()));
        let files = Files::new(&root);
        let sea = png_in_base64(2, 2);
        let reef = png_in_base64(3, 3);
        let picture = |value: &str| json!({ "variation": "dark", "token": "picture-background", "value": value });
        call(&files, "save_theme", json!({ "name": "Ocean", "format": "toml", "values": [picture("sea")], "pictures": { "sea.png": sea } })).unwrap();

        let refusing = RefusesDocuments(Files::new(&root));
        let refusal = call(&refusing, "save_theme", json!({ "name": "Ocean", "values": [picture("reef")], "pictures": { "reef.png": reef } }));
        let values_file = std::fs::read_to_string(root.join("themes/ocean/theme.toml")).unwrap();
        let sea_kept = files.files("themes/ocean").contains(&"sea.png".to_string());
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(refusal, Err("themes/ocean/theme: the disk refused".to_string()));
        assert!(values_file.contains("sea") && !values_file.contains("reef"), "{values_file}");
        assert!(sea_kept, "the picture the old values name is still there");
    }

    #[test]
    fn the_tools_refuse_what_they_cannot_do() {
        let root = std::env::temp_dir().join(format!("dry-refuse-{}", std::process::id()));
        let store = Files::new(&root);
        let call = |name: &str, arguments: Value| call(&store, name, arguments);
        call("save_theme", json!({ "name": "Ocean", "format": "toml" })).unwrap();
        call("save_theme", json!({ "name": "Twice", "format": "toml" })).unwrap();
        std::fs::write(root.join("themes/twice/theme.md"), "# Twice\n").unwrap();
        let glow = json!({ "variation": "dark", "token": "color-glow", "value": "#FFFFFF" });
        let picture = |value: &str| json!({ "variation": "dark", "token": "picture-background", "value": value });
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let not_base64 = base64::engine::general_purpose::STANDARD.decode("!!").unwrap_err();
        let refusals = [
            call("save_theme", json!({ "name": "!!!" })),
            call("save_theme", json!({ "name": "Default" })),
            call("save_theme", json!({ "name": "terminal" })),
            call("save_theme", json!({ "name": "Yaml", "format": "yaml" })),
            call("save_theme", json!({ "folder": "ocean" })),
            call("save_theme", json!({ "name": "Ocean", "values": [glow] })),
            call("save_theme", json!({ "name": "Twice" })),
            call("save_theme", json!({ "name": "Ocean", "format": "md" })),
            call("save_theme", json!({ "name": "Ocean", "pictures": { "../x.jpg": encode(b"x") } })),
            call("save_theme", json!({ "name": "Ocean", "pictures": { "Sea.PNG": encode(b"x") } })),
            call("save_theme", json!({ "name": "Ocean", "pictures": { "notes.txt": encode(b"x") } })),
            call("save_theme", json!({ "name": "Ocean", "values": [picture("sea")], "pictures": { "sea.jpg": "!!" } })),
            call("save_theme", json!({ "name": "Ocean", "values": [picture("sea")], "pictures": { "sea.jpg": encode(&[0; 1_000_001]) } })),
            call("save_theme", json!({ "name": "Ocean", "pictures": { "sea.jpg": png_in_base64(1, 1) } })),
            call("save_theme", json!({ "name": "Junk", "values": [picture("sea")], "pictures": { "sea.png": encode(b"hello") } })),
            call("save_theme", json!({ "name": "Junk", "values": [picture("sea")], "pictures": { "sea.png": png_in_base64(8193, 1) } })),
            call("save_theme", json!({ "name": "Fresh", "values": [picture("reef")] })),
            call("share_theme", json!({ "theme": "Nowhere" })),
            call("set_preferences", json!({ "theme": "Nowhere" })),
            call("set_preferences", json!({ "theme": "Ocean", "variation": "dim" })),
            call("set_preferences", json!({ "font": "No Such Font" })),
            call("place_component", json!({ "component": "slider" })),
            call("place_component", json!({ "component": "input", "data": { "label": "Name" } })),
            call("place_component", json!({ "component": "tag" })),
            call("place_component", json!({ "component": "input", "id": "My Name" })),
            call("place_component", json!({ "component": "input", "region": "middle" })),
            call("paint", json!({})),
        ]
        .map(Result::unwrap_err);
        let left: Vec<bool> = ["yaml", "fresh", "junk"].iter().map(|folder| root.join("themes").join(folder).exists()).collect();
        let ocean_files = store.files("themes/ocean");
        let preferences_left = root.join("preferences.md").exists();
        let page_left = root.join("page.md").exists();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(left, [false, false, false], "a refused save leaves no folder behind");
        assert!(ocean_files.is_empty(), "a refused save keeps no picture");
        assert!(!preferences_left, "refused preferences write nothing");
        assert!(!page_left, "a refused component writes nothing");
        assert_eq!(
            refusals,
            [
                "\"!!!\": a theme name needs a letter a-z or a digit".to_string(),
                "Default: a theme the app ships; save it under another name".to_string(),
                "terminal: a theme the app ships; save it under another name".to_string(),
                "theme.yaml: not a file this app reads (.toml, .md)".to_string(),
                "save_theme: unknown field `folder`, expected one of `name`, `format`, `values`, `pictures`".to_string(),
                "[dark] color-glow: not a token this app supports".to_string(),
                "theme.md: not read, the folder also has theme.toml".to_string(),
                "Ocean: kept as toml; a theme's format is set when it is made".to_string(),
                "../x.jpg: not a picture's name (lower-case letters, digits and dashes, at most 32)".to_string(),
                "Sea.PNG: not a picture (.jpg, .jpeg or .png)".to_string(),
                "notes.txt: not a picture (.jpg, .jpeg or .png)".to_string(),
                format!("sea.jpg: not base64 ({not_base64})"),
                "sea.jpg: 1000001 bytes; a picture is at most 1 MB".to_string(),
                "sea.jpg: no value in the theme names this picture".to_string(),
                "sea.png: not a picture this app can read (.jpg or .png)".to_string(),
                "sea.png: 8193 × 1; a picture is at most 8192 on each side".to_string(),
                "reef: named by a value, but not in the theme's folder".to_string(),
                "Nowhere: no theme by that name".to_string(),
                "Nowhere: no theme by that name (Default, Abyss, Admin, Bolt, Cat, Corporate, Cosmic, Terminal, Ocean, Twice)".to_string(),
                "dim: not a variation Ocean has (light, dark)".to_string(),
                "No Such Font: no font by that name here (one installed, or Amarante)".to_string(),
                "slider: not a component this app has (button, card, input, library, tag)".to_string(),
                "input: unknown field `label`, expected `placeholder`".to_string(),
                "tag: missing field `text`".to_string(),
                "\"My Name\": an id is letters a-z, digits and dashes".to_string(),
                "middle: not a region (header, left, content, right, footer)".to_string(),
                "paint: no tool by that name".to_string(),
            ]
        );
    }

    /// Two problems in one save are both said, in order, one line each.
    #[test]
    fn a_refusal_with_two_problems_says_both() {
        let store = Database::in_memory();
        let picture = |value: &str| json!({ "variation": "dark", "token": "picture-background", "value": value });
        let junk = base64::engine::general_purpose::STANDARD.encode(b"hello");
        let refusal = call(&store, "save_theme", json!({ "name": "Two", "values": [picture("a")], "pictures": { "a.png": junk, "b.jpg": junk } })).unwrap_err();
        assert_eq!(
            refusal,
            "a.png: not a picture this app can read (.jpg or .png)\nb.jpg: not a picture this app can read (.jpg or .png)\nb.jpg: no value in the theme names this picture"
        );
    }

    /// A kept theme keeps its own name: preferences find a theme by its exact name.
    #[test]
    fn a_save_under_another_spelling_keeps_the_kept_theme_name() {
        let root = std::env::temp_dir().join(format!("dry-spelling-{}", std::process::id()));
        let store = Files::new(&root);
        let accent = json!({ "variation": "dark", "token": "color-accent", "value": "#112233" });
        call(&store, "save_theme", json!({ "name": "Ocean", "format": "toml" })).unwrap();
        call(&store, "set_preferences", json!({ "theme": "Ocean" })).unwrap();
        let said = call(&store, "save_theme", json!({ "name": "ocean", "values": [accent] }));
        let kept = state::read_theme(&store, "ocean").unwrap().0.name;
        let loaded = state::load(&store, &[]);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(said, Ok("Ocean: saved".to_string()));
        assert_eq!(kept, "Ocean");
        assert_eq!(loaded.look.current().name, "Ocean");
        assert!(!loaded.notes.iter().any(|note| note.contains("no theme by that name")), "{:?}", loaded.notes);
    }

    /// A real small picture is kept.
    #[test]
    fn a_real_picture_is_saved() {
        let store = Database::in_memory();
        let picture = json!({ "variation": "dark", "token": "picture-background", "value": "sea" });
        let said = call(&store, "save_theme", json!({ "name": "Real", "values": [picture], "pictures": { "sea.png": png_in_base64(2, 2) } }));
        assert_eq!(said, Ok("Real: made".to_string()));
    }

    /// A component sits where it was put until a place says otherwise.
    #[test]
    fn a_component_keeps_its_region_until_one_is_given() {
        let store = Database::in_memory();
        let call = |arguments: Value| call(&store, "place_component", arguments).unwrap();
        call(json!({ "component": "library", "id": "shelf", "region": "left" }));
        call(json!({ "component": "tag", "id": "shelf", "data": { "text": "Hi" } }));
        call(json!({ "component": "tag", "id": "hello", "data": { "text": "Hi" } }));
        call(json!({ "component": "tag", "id": "status", "data": { "text": "Ok" }, "region": "footer" }));
        call(json!({ "component": "tag", "id": "status", "data": { "text": "Ok" }, "region": "content" }));
        let page: Page = state::read(&store, state::PAGE).unwrap().0;
        let regions: Vec<(&str, Region)> = page.components.iter().map(|placed| (placed.id.as_str(), placed.region)).collect();
        assert_eq!(regions, [("shelf", Region::Left), ("hello", Region::Content), ("status", Region::Content)]);
    }

    /// A page written with a `## card` for each card: placing by an id
    /// derived from the order changes that card, a new one goes last, and
    /// the answers name the id.
    #[test]
    fn a_component_is_placed_by_the_id_its_order_gives_it() {
        let root = std::env::temp_dir().join(format!("dry-place-derived-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let store = Files::new(&root);
        store.write_bytes("page.md", b"## card\n- text: One\n\n## input\n\n## card\n- text: Two\n").unwrap();
        let said = |arguments: Value| call(&store, "place_component", arguments);
        assert_eq!(said(json!({ "component": "card", "id": "card-2", "data": { "text": "Changed" } })), Ok("card-2: card changed".to_string()));
        assert_eq!(said(json!({ "component": "card", "data": { "text": "Three" } })), Ok("card-3: card placed".to_string()));
        assert_eq!(said(json!({ "component": "tag", "id": "name", "data": { "text": "Hi" } })), Ok("name: tag placed".to_string()));
        let kept = std::fs::read_to_string(root.join("page.md")).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let headers: Vec<&str> = kept.lines().filter(|line| line.starts_with("## ")).collect();
        assert_eq!(headers, ["## card", "## input", "## card", "## card", "## tag"], "{kept}");
        assert!(kept.contains("- text: Changed") && kept.contains("- id: name") && !kept.contains("- id: card"), "{kept}");
    }

    #[test]
    fn the_tools_work_the_same_on_a_database() {
        let store = Database::in_memory();
        let call = |name: &str, arguments: Value| call(&store, name, arguments);
        let accent = json!({ "variation": "dark", "token": "color-accent", "value": "#409CFF" });
        call("save_theme", json!({ "name": "Ocean", "format": "toml", "values": [accent] })).unwrap();
        let said = call("set_preferences", json!({ "theme": "Ocean", "variation": "dark", "font": "Amarante" })).unwrap();
        call("place_component", json!({ "component": "tag", "data": { "text": "Hi" } })).unwrap();
        let shared: Value = serde_json::from_str(&call("share_theme", json!({ "theme": "Ocean" })).unwrap()).unwrap();
        assert_eq!(said, "showing dashboard in Ocean, dark, in Amarante");
        assert_eq!(shared, json!({ "name": "Ocean", "values": [accent], "pictures": {} }));
        assert_eq!(call("save_theme", json!({ "name": "Yaml", "format": "yaml" })).unwrap_err(), "theme.yaml: not a file this app reads (.toml, .md)");
    }
}
