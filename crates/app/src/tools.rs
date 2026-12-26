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

use dry_core::models::{Role, SYSTEM, in_force};
use dry_core::pet::{self};
use dry_core::ui::{Given, Route, Ui};
use dry_core::voice::{self, VoicePicks};
use dry_core::{Page, Placed, Preferences, Region, plain};
use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::describe::{self, Description};
use crate::models::{Current, choose};
use crate::store::Store;
use crate::instances::kept::Kept;
use crate::instances::steered::Steered;
use crate::{components, fonts, kinds, live, network, state};
use dry_core::instances::{Action, Begin};

/// Every tool, described, in name order: the desktop's `--tools`, and the
/// page Permissions. Not the names that stay for old files alone
/// (`kinds::OLD`). (A browser's page gets one function, `dry.call`.)
pub fn list() -> Vec<Description> {
    let mut tools: Vec<Description> =
        inventory::iter::<Entry>.into_iter().filter(|entry| !kinds::is_hidden(entry.name)).map(|entry| describe::describe(entry.name, (entry.schema)())).collect();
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

pub fn entry(name: &str) -> Option<&'static Entry> {
    inventory::iter::<Entry>.into_iter().find(|entry| entry.name == name)
}

/// The names of what a tool takes.
pub fn takes(entry: &Entry) -> Vec<String> {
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
pub fn routed(ui: &Ui, page: &str, route: &str) -> Result<Route, String> {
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

/// One tool in the list. `tool!` makes one for each tool it is given.
pub struct Entry {
    pub name: &'static str,
    /// The JSON Schema of the tool's arguments, their docs included. Only
    /// `list` reads it, and a browser lists no tools; the field stays so a
    /// tool is written once for every target.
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

// ── Everything the app keeps (`kinds.rs`) ────────────────────────────────

/// Do a change to a thing of a kind, asked for by any of the calls there are for it.
fn changed(store: &dyn Store, tool: &str, with: Value) -> Result<String, String> {
    let asked = kinds::asked(store, tool, &with)?.ok_or_else(|| format!("{tool}: changes nothing the app keeps"))?;
    asked.planned(store)?.run(store)
}

tool! {
    /// What the app is made of and keeps: with no kind, every kind and which
    /// calls each has; with one, the names of all there are of it.
    fn list(
        store: &dyn Store,
        /// The kind, by its name; or an object's own name, e.g. "projects",
        /// for what is kept of it. Left out, all of them are named.
        kind: Option<String>,
    ) -> Result<String, String> {
        kinds::list(store, kind.as_deref().unwrap_or_default())
    }
}

tool! {
    /// One thing as its text, or one value of it. Of pictures beside it, only
    /// their names and sizes are told, unless they are asked for.
    fn read(
        store: &dyn Store,
        /// What: its kind, "/" and its name, e.g. "page/home", "theme/Sea" or
        /// "projects/dry"; for one value, "#" and its key after that, e.g.
        /// "theme/Sea#dark.color-accent".
        address: String,
        /// "yes": as one JSON value that save takes back, with the files beside
        /// it in base64, to copy it under another name or send it to someone.
        with_files: Option<String>,
    ) -> Result<String, String> {
        let (kind, name, key) = kinds::address(&address);
        match with_files.as_deref().map(network::yes_or_no).transpose()? {
            Some(true) => kinds::shared(store, kind, name),
            _ => kinds::read(store, kind, name, key),
        }
    }
}

tool! {
    /// Keep a thing under its name, a new one or a changed one, from its whole
    /// text; of a theme, only the lines that change. It is checked first, and
    /// a mistake is said with its line. A change to a page, a component, an
    /// object or a pet that is there waits: confirm_ui keeps it, discard_ui
    /// drops it. When a model calls this nothing waits: the person is shown
    /// the whole change first.
    fn save(
        store: &dyn Store,
        /// Its kind, as list names it.
        kind: String,
        /// Its name. Left out for the prompt, and for all of the person's keys
        /// as one file.
        name: Option<String>,
        /// Its text, as read gives one of the same kind.
        text: String,
        /// A theme's pictures, by file name (lower-case letters, digits and
        /// dashes, then .jpg, .jpeg or .png), each in base64, at most 1 MB; a
        /// value names a picture without its extension. Those not given stay.
        files: Option<BTreeMap<String, String>>,
    ) -> Result<String, String> {
        changed(store, "save", json!({ "kind": kind, "name": name, "text": text, "files": files }))
    }
}

tool! {
    /// Change one value of a thing and leave the rest as it is. `list` with
    /// nothing says of every kind whether it has this call.
    fn set(
        store: &dyn Store,
        instances: &dyn Steered,
        /// Which value: "theme/Sea#dark.color-accent", "projects/dry#title",
        /// "preference/font".
        address: String,
        /// What it is from now on. Left out: its own value is taken away, and
        /// what is under it shows again.
        value: Option<String>,
    ) -> Result<String, String> {
        let (tool, with) = kinds::meant("set", json!({ "address": address, "value": value }))?;
        if tool != "set" {
            return call_on(store, instances, &tool, with);
        }
        changed(store, "set", with)
    }
}

tool! {
    /// Take away a thing of the person's own; where it was over one the app
    /// ships, that one is there again. What is still as the app ships it is
    /// refused, or itself taken away where its kind lets it. Refused while
    /// something uses it, which is said.
    fn remove(
        store: &dyn Store,
        /// Its kind, as list names it.
        kind: String,
        /// Its name; left out for the prompt, and for all of the person's keys.
        name: Option<String>,
    ) -> Result<String, String> {
        changed(store, "remove", json!({ "kind": kind, "name": name }))
    }
}

// The names there were before for one kind each (`kinds::OLD`): pages, routes, keys files, engine files
// and running instances have them. They are listed nowhere.

tool! {
    /// Make a theme, or change a kept one, with its pictures, all of it or none: the values given are set over its own. (`save` does it now.)
    fn save_theme(
        store: &dyn Store,
        /// The theme's name.
        name: String,
        /// The format a new one is kept in: "md" or "toml".
        format: Option<String>,
        /// The values to set.
        #[serde(default, deserialize_with = "one_or_many")]
        values: Option<Vec<TokenValue>>,
        /// The pictures its values name, by file name, in base64.
        pictures: Option<BTreeMap<String, String>>,
    ) -> Result<String, String> {
        changed(store, "save_theme", json!({ "name": name, "format": format, "values": values, "pictures": pictures }))
    }
}

tool! {
    /// Take away a theme made here, with its pictures. (`remove` does it now.)
    fn remove_theme(
        store: &dyn Store,
        /// The theme's name.
        theme: String,
    ) -> Result<String, String> {
        changed(store, "remove_theme", json!({ "theme": theme }))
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
    /// with alpha; a size, a number 0 or more; a scale, "1.6x"; a weight,
    /// "bold"; a font installed here, or "same"; or a picture's name, or "none".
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

tool! {
    /// The whole theme as one JSON value, as save_theme takes it. (`read` does it now.)
    fn share_theme(
        store: &dyn Store,
        /// The theme's name.
        theme: String,
    ) -> Result<String, String> {
        serde_json::to_string_pretty(&kinds::whole_theme(store, &theme)?).map_err(|problem| problem.to_string())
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
        let mut saved = match kinds::folder_for(&shown.name) {
            Ok(_) => serde_json::json!({ "name": shown.name }),
            Err(_) => kinds::copy_of_mine(store, shown)?,
        };
        let theme = saved["name"].as_str().unwrap_or_default().to_string();
        let (values, pictures) = crate::wallpaper::in_every_variation(&picture, shown)?;
        let mut all = saved["values"].as_array().cloned().unwrap_or_default();
        // The picture it had is named no more, so it goes with these.
        all.retain(|value| value["token"] != crate::wallpaper::TOKEN);
        all.extend(values);
        (saved["values"], saved["pictures"]) = (all.into(), pictures.into());
        call(store, "save_theme", saved)?;
        // To paint it took a while. What the person picked meanwhile stays: another variation, or another
        // theme, beside which this one is kept.
        let now: Preferences = state::read_or_new(store, state::PREFERENCES);
        let (now, _) = state::read_themes(store).0.with_preferences(&now, &fonts::installed());
        if now.current().name != shown.name {
            return Ok(format!("the wallpaper is in the theme {theme}; another theme was picked meanwhile, and stays"));
        }
        call(store, "set_preferences", serde_json::json!({ "theme": theme, "variation": now.variation_name() }))?;
        Ok(match picture.trim() {
            "none" => format!("{theme} is shown, with no wallpaper"),
            _ => format!("the wallpaper is in the theme {theme}, which is shown now"),
        })
    }
}

tool! {
    /// Pick the page, the pet, the theme, the variation and the font the app shows,
    /// now and at every start (but the page: `opens` says which one the app
    /// opens on), and set values of the person's own on top of
    /// whichever theme is picked. Only what is given changes, and nothing
    /// changes if any of it cannot be shown. Give none to see what the app
    /// shows.
    fn set_preferences(
        store: &dyn Store,
        instances: &dyn Steered,
        /// A page's name, e.g. "dashboard", "home" or "gallery", or one
        /// given to save.
        page: Option<String>,
        /// The page the app opens on at every start, by its name; the
        /// dashboard until one is picked.
        opens: Option<String>,
        /// A pet's name: "cat", "journey", one given to save, or "none".
        pet: Option<String>,
        /// What the pet reacts to: "all" its file has a hook for, "few" (the
        /// agent waits, answered or failed), or "none".
        reactions: Option<String>,
        /// When what moves by itself (the pet, a card arriving) is drawn less
        /// often, to save power: "system" (while the system is in its own low
        /// power mode; in a browser that tells, on a low battery), "on" or
        /// "off".
        saving: Option<String>,
        /// A theme's name: one the app ships, e.g. "Default" or "Terminal",
        /// or one given to save.
        theme: Option<String>,
        /// The variation, e.g. "dark": "light", "dark", or one of the
        /// theme's own.
        variation: Option<String>,
        /// A font's family name, shown over any theme's: one installed on
        /// this machine, or "Amarante", which the app carries. "" gives the
        /// theme's back.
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
        /// colour, a size or a part of a text style, in "light" or "dark". An empty value takes the
        /// person's own away, so the theme's shows again.
        values: Option<Vec<TokenValue>>,
        /// How large panes are, and which are put away: of the chat, the
        /// frame and the pages with a list beside. An empty list changes
        /// nothing and tells every pane, its size and its bounds. (The
        /// workspace's panes are `resize_pane`'s.)
        panes: Option<Vec<PaneSize>>,
    ) -> Result<String, String> {
        // An empty one takes back what was picked: it is as the app ships it again.
        fn given(one: &Option<String>) -> Option<&String> {
            one.as_ref().filter(|words| !words.is_empty())
        }
        // None kept yet: everything as built in.
        let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
        let changes = page.is_some() || opens.is_some() || pet.is_some() || reactions.is_some() || saving.is_some() || theme.is_some() || variation.is_some() || font.is_some() || language.is_some() || instance.is_some() || session.is_some() || engine.is_some() || values.is_some();
        for TokenValue { variation, token, value } in values.unwrap_or_default() {
            let base = dry_core::VARIATIONS.iter().position(|base| *base == variation).ok_or_else(|| format!("{variation}: your own values are kept in light or dark"))?;
            match value.trim() {
                "" => preferences.own_mut(base).remove(&token),
                value => preferences.own_mut(base).insert(token, value.to_string()),
            };
        }
        for name in [given(&page), given(&opens)].into_iter().flatten() {
            state::ui(store, &mut Vec::new()).page(name)?;
        }
        if let Some(name) = given(&pet) {
            state::pet(store, name)?;
        }
        if let Some(name) = given(&reactions) {
            pet::Reactions::named(name)?;
        }
        if let Some(name) = given(&saving) {
            dry_core::LowPower::named(name)?;
        }
        if let Some(id) = given(&instance)
            && instances.open(id).is_none()
        {
            return Err(format!("{id}: no instance by that id"));
        }
        if let Some(name) = given(&engine)
            && !crate::board::engine_known(store, name)
        {
            let names: Vec<String> = crate::instances::engines(Some(store)).into_iter().map(|(name, _)| name).collect();
            return Err(format!("{name}: not an engine there is ({})", names.join(", ")));
        }
        // The home page shows one engine and its runs together: an
        // instance opened brings its engine, and an engine picked brings
        // the newest of its runs, or none.
        let engine_of = |id: &str| instances.open(id).map(|shown| shown.instance.engine);
        match (given(&engine), given(&instance)) {
            (Some(name), None) => {
                let open = preferences.view.instance.as_deref().and_then(engine_of);
                if open.as_deref() != Some(name.as_str()) {
                    preferences.view.instance = instances.list().into_iter().rfind(|card| card.engine == *name).map(|card| card.id);
                }
            }
            (None, Some(id)) => preferences.view.engine = engine_of(id).or(preferences.view.engine.take()),
            _ => {}
        }
        if let Some(id) = given(&session) {
            crate::sessions::read(store, id)?;
        }
        let opened = given(&session).cloned();
        let is_shown_only = page.is_some() && opens.is_none();
        let (view, look) = (&mut preferences.view, &mut preferences.look);
        let picks = [
            (engine, &mut view.engine),
            (pet, &mut view.pet),
            (reactions, &mut view.reactions),
            (saving, &mut view.saving),
            (page, &mut view.page),
            (opens, &mut view.opens),
            (instance, &mut view.instance),
            (session, &mut view.session),
            (theme, &mut look.theme),
            (variation, &mut look.variation),
            (font.map(|font| if font == dry_core::BY_THEME { String::new() } else { font }), &mut look.font),
            (language, &mut look.language),
        ];
        for (one, had) in picks.into_iter().filter(|(one, _)| one.is_some()) {
            *had = one.filter(|words| !words.is_empty());
        }
        // The check the app makes when it reads them: refuse what it would skip.
        let (shown, problems) = state::read_themes(store).0.with_preferences(&preferences, &fonts::installed());
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        let panes = match &panes {
            None => None,
            Some(sizes) => {
                let arranged = arrange::arranged(state::changeable(state::read_or_new(store, state::ARRANGED))?, sizes, &shown)?;
                Some((arranged, !sizes.is_empty()))
            }
        };
        if changes {
            state::write(store, state::PREFERENCES, None, &preferences)?;
        }
        if let Some((arranged, true)) = &panes {
            state::write(store, state::ARRANGED, None, arranged)?;
        }
        // Last, when all of it can be shown: an ended session that is
        // opened is asked for again.
        if let Some(id) = &opened {
            crate::sessions::opened(store, id)?;
        }
        let page = preferences.view.page.as_deref().unwrap_or(crate::pages::OPENING);
        let told = panes.map(|(arranged, _)| format!("; {}", arrange::said(&arranged, &shown))).unwrap_or_default();
        // So that nobody takes the page shown now for the one it starts on.
        let first = preferences.view.opens.as_deref().unwrap_or(crate::pages::OPENING);
        let told = if is_shown_only && first != page { format!("{told}. The app opens on {first} at every start; `opens` sets that") } else { told };
        Ok(format!("showing {page} in {}, {}, in {}{told}", shown.current().name, shown.variation_name(), shown.font()))
    }
}

tool! {
    /// Set how the app hears and speaks, now and at every start: who does
    /// it, and what can be set of them. Only what is given changes, and
    /// nothing changes if any of it cannot be used. Give none to see how it
    /// is, with every model there is and what each lets you set.
    fn set_voice(
        store: &dyn Store,
        /// The language spoken, by its code or name, e.g. "en-GB"; or "By the
        /// language", for the app's own.
        language: Option<String>,
        /// The voice that reads aloud, by its name, of whoever speaks; or "By
        /// the language", for the language's own.
        voice: Option<String>,
        /// How fast it reads: 1 is the voice's own, from 0.5 to 2.
        speed: Option<String>,
        /// What is said before a command, 4 letters or more, e.g. "hey dry".
        wake_word: Option<String>,
        /// How many seconds of silence send a command, from 0.5 to 10.
        silence: Option<String>,
        /// Whether the chat's model mends dictated words: "on" or "off".
        mending: Option<String>,
        /// Whether sound may leave this device to be turned into words, where
        /// nothing on it can: "yes" or "no". It is for whoever listens now,
        /// and of a server only for the address it has now; that address
        /// itself is a yes to it alone.
        may_send_sound: Option<String>,
        /// Who turns speech into words, by the model's name, e.g. "system".
        listen: Option<String>,
        /// Who reads aloud, by the model's name, e.g. "system".
        speak: Option<String>,
        /// The model that `option` or `files` is about, by its name.
        model: Option<String>,
        /// What is set of `model`, to `value`: as its file names it, e.g.
        /// "speed".
        option: Option<String>,
        /// What `option` is set to, e.g. "1.25"; empty: its own again.
        value: Option<String>,
        /// What to do with the files of `model`: "fetch" them, "stop" fetching,
        /// or "remove" them. A fetch waits until they are here, and goes on
        /// where one was cut off.
        files: Option<String>,
    ) -> Result<String, String> {
        let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
        let app_language = preferences.look.language.as_deref().and_then(dry_core::ui::Language::named).unwrap_or(&dry_core::ui::LANGUAGES[0]);
        let before = preferences.clone();
        let current = |preferences: &Preferences| Current::read(store, preferences, &voice::Settings::read(&preferences.voice, app_language.code).0.language, &mut Vec::new());
        for (role, id) in [(Role::Listen, &listen), (Role::Speak, &speak)] {
            if let Some(id) = id {
                choose::point(&mut preferences, &current(&before), role, id)?;
            }
        }
        // The voice, its speed and the yes are of whoever speaks and listens: for one other than the
        // device itself they are kept with its parameters.
        let now = current(&preferences);
        let (speaks, listens) = (now.picked(Role::Speak), now.picked(Role::Listen));
        let mut given = VoicePicks { language, voice, speed, wake_word, silence, mending, may_send_sound };
        let own = |given: Option<String>| given.map(|value| if value == voice::BY_LANGUAGE { String::new() } else { value });
        if speaks.id != SYSTEM {
            for (key, value) in [("voice", own(given.voice.take())), ("speed", given.speed.take())] {
                if let Some(value) = value {
                    choose::set(&mut preferences, speaks, key, &value)?;
                }
            }
        }
        if listens.id != SYSTEM && let Some(yes) = given.may_send_sound.take() {
            choose::may_send(&mut preferences, &now, listens, &yes)?;
        }
        let problems = voice::Settings::read(&given, app_language.code).1;
        if !problems.is_empty() {
            return Err(problems.join("\n"));
        }
        preferences.voice = given.over(preferences.voice);
        let mut done = String::new();
        match (model, option, files) {
            (None, None, None) => {}
            (Some(id), Some(option), None) => {
                let model = now.model(&id)?;
                if model.roles.contains(&Role::Think) {
                    return Err(format!("{id}: it thinks; change_model sets that"));
                }
                choose::set(&mut preferences, model, &option, value.as_deref().unwrap_or_default())?;
            }
            (Some(id), None, Some(what)) => done = choose::files(&now, &id, &what)?,
            _ => return Err("model: give it with an option and its value, or with files".to_string()),
        }
        if preferences != before {
            state::write(store, state::PREFERENCES, None, &preferences)?;
        } else if done.is_empty() && listen.is_none() && speak.is_none() {
            done = choose::all(&now, &[Role::Listen, Role::Speak]);
        }
        let now = current(&preferences);
        let set = in_force(voice::Settings::read(&preferences.voice, app_language.code).0, &now.values(), now.picked(Role::Listen), now.picked(Role::Speak));
        let mending = if set.mends { "on" } else { "off" };
        let whole = format!("{}, speed {}, wake word {}, {} s of silence, mending {mending}, heard by {}, spoken by {}", set.language_name(), set.speed, set.wake, set.silence.as_secs_f32(), now.picked(Role::Listen).id, now.picked(Role::Speak).id);
        Ok([whole, done].into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n"))
    }
}

tool! {
    /// Open one thing that runs, as a press on its line in the window's
    /// list of what runs does: in the workspace, as a tab of the pane
    /// that has the focus (or where it is a tab already), and the
    /// workspace is the page shown. It is also the one its own page has
    /// open (an instance on the instance page, a session on the sessions
    /// page), by set_preferences with the id, so a session whose program
    /// has ended is started again, as there. A task of the super agent is
    /// no tab: it is opened on the page Super agent, beside its map, and
    /// that is the page shown.
    fn open_running(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The id of an instance, e.g. "helper-1", of a session, e.g. "shell-1", or a task's name.
        id: String,
    ) -> Result<String, String> {
        let (page, which) = if instances.open(&id).is_some() {
            (crate::running::INSTANCE_PAGE, "instance")
        } else if crate::sessions::read(store, &id).is_ok() {
            (crate::running::SESSIONS_PAGE, "session")
        } else if store.agents().is_ok_and(|files| chat::quest::quest(&files, &id).is_ok()) {
            // A task is opened on the super agent's map.
            call_on(store, instances, "open_quest", serde_json::json!({ "quest": id }))?;
            return call_on(store, instances, "set_preferences", serde_json::json!({ "page": crate::running::TASKS_PAGE }));
        } else {
            return Err(format!("{id}: nothing that runs has that id (an instance's, e.g. helper-1, a session's, e.g. shell-1, or a task's)"));
        };
        // It is a tab of the workspace, which is the page that shows it.
        let page = crate::workspace::act::listed(store, instances, page, &id)?;
        call_on(store, instances, "set_preferences", serde_json::json!({ "page": page, which: id }))
    }
}

tool! {
    /// Go to the next thing that needs you: a task that asked, went wrong
    /// or whose model said nothing for long, an instance that waits for a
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
        // (As the window lists it: the tasks, the instances and the sessions.)
        let loaded = state::load_from(store, &fonts::installed(), instances, &network::Network::from_store(store), &[]);
        let running = loaded.data.records(crate::frame::RUNNING).to_vec();
        let page = preferences.view.page.as_deref().unwrap_or(crate::pages::OPENING);
        // On the workspace's page, the one shown is its focused pane's.
        let running = crate::workspace::act::in_front(store, instances, running, page);
        match crate::running::next_waiting(&running, page) {
            Some(id) => call_on(store, instances, "open_running", serde_json::json!({ "id": id })),
            // (A chat is in no state: only the app it goes on in knows of it.)
            None if crate::chat::ink::running_in(store, crate::words::spoken(store)).iter().any(|one| one.state == crate::running::State::NeedsYou) => call_on(store, instances, "set_preferences", serde_json::json!({ "page": "chat" })),
            None => Err(crate::words::spoken(store).say(dry_core::ui::word::RUNNING_NOTHING_NEEDS_YOU).to_string()),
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
        Ok(far) if session.mode == dry_core::machine::Mode::Connect => format!(". It shows {}, which runs there", far.place(crate::words::spoken(store))),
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
    /// Add a page, a component, an object or a pet, or change one: the change waits for confirm_ui. (`save` does it now.)
    fn save_ui(
        store: &dyn Store,
        /// What it is: "object", "component", "page" or "pet".
        kind: String,
        /// Its name.
        name: String,
        /// Its Markdown; empty, to take it away.
        text: String,
    ) -> Result<String, String> {
        changed(store, "save_ui", json!({ "kind": kind, "name": name, "text": text }))
    }
}

tool! {
    /// One page, component, object or pet as one JSON value, as save_ui takes it. (`read` does it now.)
    fn share_ui(
        store: &dyn Store,
        /// What it is: "object", "component", "page" or "pet".
        kind: String,
        /// Its name.
        name: String,
    ) -> Result<String, String> {
        kinds::folder_of(&kind).and_then(|_| kinds::shared(store, &kind, &name))
    }
}

tool! {
    /// Keep the change that waits: it shows from now on.
    fn confirm_ui(
        store: &dyn Store,
        /// What it is, as given to save.
        kind: String,
        /// Its name, as given to save.
        name: String,
        /// Which change is meant, as its notice has it: refused when another
        /// waits by now. Left out, the one that waits.
        change: Option<String>,
    ) -> Result<String, String> {
        still_waits(store, &kind, &name, change)?;
        // Planned again: what the app has may have changed since.
        let asked = kinds::asked(store, "confirm_ui", &json!({ "kind": kind, "name": name }))?.ok_or("no change waits")?;
        asked.planned(store)?.keep(store)
    }
}

/// A change waits, and it is the one the person was shown, where they say which.
fn still_waits(store: &dyn Store, kind: &str, name: &str, change: Option<String>) -> Result<(), String> {
    let waits = kinds::waiting(store, kind, name)?;
    match change.is_none_or(|change| change == state::change_id(&waits)) {
        true => Ok(()),
        false => Err(format!("{name}: another change waits by now, so nothing was done; look at it first")),
    }
}

tool! {
    /// Drop the change that waits: it stays as it is.
    fn discard_ui(
        store: &dyn Store,
        /// What it is, as given to save.
        kind: String,
        /// Its name, as given to save.
        name: String,
        /// Which change is meant, as its notice has it: refused when another
        /// waits by now. Left out, the one that waits.
        change: Option<String>,
    ) -> Result<String, String> {
        still_waits(store, &kind, &name, change)?;
        store.remove_bytes(&state::pending_file(kinds::folder_of(&kind)?, &name))?;
        Ok(format!("{name}: the change was dropped"))
    }
}

tool! {
    /// Keep the person's own keys file, whole; empty, it is taken away. (`save` does it now.)
    fn save_keys(
        store: &dyn Store,
        /// The whole file.
        text: String,
    ) -> Result<String, String> {
        changed(store, "save_keys", json!({ "text": text }))
    }
}

tool! {
    /// Keep the person's own prompt, whole; empty, it is taken away. (`save` does it now.)
    fn save_prompt(
        store: &dyn Store,
        /// The whole file.
        text: String,
    ) -> Result<String, String> {
        changed(store, "save_prompt", json!({ "text": text }))
    }
}

tool! {
    /// Everything a page can show. `ui`: the elements, components and
    /// objects a file given to save may name, what each is and takes.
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
        match kinds::asked(store, "save_data", &json!({ "place": place, "values": values, "id": id }))? {
            Some(asked) => asked.planned(store)?.run(store),
            // One of the app's own places stands for another tool.
            None => live::save(store, instances, state::ui(store, &mut Vec::new()).place(&place)?, id.as_deref(), values.as_ref()),
        }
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
        /// out, "builder", which works in phases (plan, build, prove),
        /// "designer", which changes the app itself with the app's tools, or
        /// "coder", a program of the person's with the tools it brings itself:
        /// it can do what the person can in a terminal, and asks as it is set to.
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
        /// For an engine whose program works with its own tools ("coder"):
        /// how it asks before it does something, one of the ways its model's
        /// file names, e.g. "manual", "acceptEdits" or "plan". Left out: the
        /// first of them, which asks.
        mode: Option<String>,
        /// For the same: which of its models the program asks, by the
        /// program's own name for it. Left out: the one it is set to.
        its_model: Option<String>,
        /// A page's name, e.g. "server": the app goes to that page, and the
        /// new instance is the one it shows. Left out: nothing is opened.
        open: Option<String>,
    ) -> Result<String, String> {
        if !instances.may_start() {
            return Err("The server this app is connected to does not let its clients start instances.".to_string());
        }
        let engine = engine.unwrap_or_else(|| crate::instances::ENGINE.to_string());
        let begin = Begin { folder, mode, its_model };
        let ids = || instances.list().into_iter().map(|instance| instance.id).collect::<Vec<String>>();
        let before = ids();
        let said = instances.start(&engine, model.as_deref(), None, &begin)?;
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
        /// The engine it runs: "helper", "builder", "designer" or "coder". Left out: the one
        /// the home page shows.
        engine: Option<String>,
        /// The folder, as for start_instance.
        folder: Option<String>,
        /// How it asks, as for start_instance.
        mode: Option<String>,
        /// Which of its models, as for start_instance.
        its_model: Option<String>,
        /// A page's name, e.g. "home": the app goes to that page. Left
        /// out: the page shown stays, and the run is still the open one.
        open: Option<String>,
    ) -> Result<String, String> {
        if words.trim().is_empty() {
            return Err(crate::words::spoken(store).say(dry_core::ui::word::TILES_NO_WORDS).to_string());
        }
        if !instances.may_start() {
            return Err("The server this app is connected to does not let its clients start instances.".to_string());
        }
        // Asked before anything is started: a run with no model to ask
        // would only be kept to fail.
        let engine = engine.unwrap_or_else(|| crate::board::home_engine(store, &state::read_or_new(store, state::PREFERENCES)));
        // (One that is a program by its own file needs none kept here.)
        let has_its_own = crate::instances::engine_named(store, &engine).is_ok_and(|engine| engine.has_its_own());
        if instances.kept_here() && !has_its_own && crate::instances::models::to_ask(store).is_empty() {
            return Err(crate::words::spoken(store).say(dry_core::ui::word::TILES_NO_MODEL).to_string());
        }
        let ids = || instances.list().into_iter().map(|instance| instance.id).collect::<Vec<String>>();
        let before = ids();
        let started = instances.start(&engine, None, Some(&words), &Begin { folder, mode, its_model })?;
        // The new one is the one that was not there before. A far server's comes a moment later:
        // with none picked, the newest of its engine is the open one once it is there.
        let mut shows = match ids().into_iter().find(|id| !before.contains(id)) {
            Some(id) => serde_json::json!({ "instance": id }),
            None => serde_json::json!({ "engine": engine, "instance": "" }),
        };
        if let Some(page) = open {
            shows["page"] = page.into();
        }
        call_on(store, instances, "set_preferences", shows)?;
        Ok(started)
    }
}

tool! {
    /// Go to one thing, as a press on its tile on the dashboard does: a
    /// run ("run:helper-1": the home page, with that instance open and its
    /// engine shown), a session ("session:shell-1": the server page, with
    /// it open), an engine ("engine:builder": the home page showing it) or a
    /// page ("page:models").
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
    /// Put a pinned page back as the app ships it. (`remove` does it now.)
    fn reset_page(
        store: &dyn Store,
        /// "dashboard", "home" or "settings".
        page: String,
    ) -> Result<String, String> {
        changed(store, "reset_page", json!({ "page": page }))
    }
}

tool! {
    /// Run one of the person's own tools, a file of theirs (the kind `tool`),
    /// and give back what it says.
    fn run_tool(
        store: &dyn Store,
        /// Its name, e.g. "bins".
        tool: String,
        /// What it is given, a value for each name it takes: {"street":
        /// "High Street"}. Of one that is a server: `call`, which of its
        /// tools, and `with`, what that is given; left out, it lists them.
        with: Option<Value>,
    ) -> Result<String, String> {
        let ready = own::Ready::of(store, &json!({ "tool": tool, "with": with }))?;
        // (Called so, the person called it: a model's call goes by `tools/model.rs`.)
        ready.let_run(store)?;
        let came = ready.run("the person", &Default::default());
        own::end("the person");
        came
    }
}

tool! {
    /// Look again at one of the person's own tools that stands on the
    /// dashboard. It may run by itself from then on, until its file changes.
    fn show_tool(
        store: &dyn Store,
        /// Its name, e.g. "bins".
        tool: String,
    ) -> Result<String, String> {
        let ready = own::Ready::of(store, &json!({ "tool": tool }))?;
        ready.let_run(store)?;
        #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
        own::look(ready);
        Ok(format!("{tool}: it is looked at"))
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
        /// The id of the question the person was shown, e.g. "call-2~41", as
        /// the instance's `asks` gives it. Each asking has its own: the answer
        /// is refused when another question waits now, about the same call too.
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
    /// Go on with an instance in a terminal of this computer: the session
    /// of its program, in its folder, as the person's own. Only for one
    /// whose program has its own tools, once it rests. When that terminal
    /// has ended, what is said to the instance goes on from there.
    fn open_in_terminal(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "coder-1".
        id: String,
    ) -> Result<String, String> {
        let session = crate::host::goes_on(store, &id)?;
        call_on(store, instances, "set_preferences", serde_json::json!({ "session": session.id }))?;
        crate::workspace::act::started(store, instances, &session.id);
        Ok(format!("{id}: it goes on in the terminal {}", session.id))
    }
}

tool! {
    /// Change who thinks, from now on: for an instance (its run stays), or
    /// with no id for the chat, and what is set of a model there. An endpoint
    /// file is read again, so the same name takes in one that was edited. One
    /// that failed goes on. With only the address changed, a reply already
    /// being waited for is still taken: stop it first to ask again at once.
    /// Give nothing to see who thinks in the chat, and who could.
    fn change_model(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The instance's id, e.g. "helper-1". Left out: the chat.
        id: Option<String>,
        /// The model, by its file's name, e.g. "local".
        model: Option<String>,
        /// For the chat: what is set of `model`, to `value`, e.g.
        /// "temperature"; who thinks stays.
        option: Option<String>,
        /// What `option` is set to, e.g. "0.3"; empty: its own again.
        value: Option<String>,
    ) -> Result<String, String> {
        if let Some(id) = id {
            return match (model, option) {
                (Some(model), None) => instances.change_model(&id, &model),
                _ => Err(format!("{id}: give the model it asks from now on, and no option")),
            };
        }
        let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
        let now = Current::read(store, &preferences, voice::LANGUAGES[0].0, &mut Vec::new());
        match (model, option) {
            (None, None) => return Ok(choose::all(&now, &[Role::Think])),
            (None, Some(_)) => return Err("model: give the one whose option it is".to_string()),
            (Some(model), None) => {
                choose::point(&mut preferences, &now, Role::Think, &model)?;
                crate::models::paired::is_picked_here(store)?;
            }
            (Some(model), Some(option)) => {
                let model = now.model(&model)?;
                if !model.roles.contains(&Role::Think) {
                    return Err(format!("{}: it does not think; set_voice sets that", model.id));
                }
                choose::set(&mut preferences, model, &option, value.as_deref().unwrap_or_default())?;
            }
        }
        state::write(store, state::PREFERENCES, None, &preferences)?;
        Ok(format!("{} thinks in the chat", preferences.models.of(Role::Think)))
    }
}

tool! {
    /// Keep an endpoint file: where a model is reached. (`save` does it now.)
    fn save_model(
        store: &dyn Store,
        /// Its name, e.g. "local".
        name: String,
        /// The file.
        text: String,
    ) -> Result<String, String> {
        changed(store, "save_model", json!({ "name": name, "text": text }))
    }
}

tool! {
    /// Ask a model server which models it has, at <address>/models. One of
    /// them is kept with `save`, as a model's file. Not from a browser page.
    fn look_at_models(
        _store: &dyn Store,
        /// The server's address, up to the version, e.g. "http://127.0.0.1:1234/v1".
        address: String,
        /// The name of the environment variable that holds the server's key,
        /// e.g. "OPENAI_API_KEY". Never the key itself. Left out: no key.
        key: Option<String>,
    ) -> Result<String, String> {
        crate::instances::models::look(&address, key.as_deref().unwrap_or_default())
    }
}

tool! {
    /// Keep a program on this computer as a model to ask. (`save` does it now.)
    fn add_command_model(
        store: &dyn Store,
        /// The name an instance asks it by.
        name: String,
        /// The command, as typed in a terminal, e.g. "claude -p".
        command: String,
    ) -> Result<String, String> {
        changed(store, "add_command_model", json!({ "name": name, "command": command }))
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
    /// Choose where the chat's agents work and when a command on this
    /// computer asks first. Only what is given changes. An agent's own file
    /// may name another place for itself.
    fn set_agents_work(
        store: &dyn Store,
        /// "sandbox" (a Linux machine that reaches nothing of the person's)
        /// or "computer" (this computer, with everything on it).
        place: Option<String>,
        /// When a command on this computer waits for a yes: "every command",
        /// "once a request" or "never". With "never" an agent does whatever
        /// the person could, unseen.
        asks: Option<String>,
        /// The folder on this computer that the agents' folders are in, such
        /// as "~/dry". Blank: that one again.
        home: Option<String>,
        /// "on" to let an agent that works elsewhere ask for this computer:
        /// the person is then asked each time. "off": it is told that it may not.
        agents_may_ask: Option<String>,
    ) -> Result<String, String> {
        crate::place::set(store, place.as_deref(), asks.as_deref(), home.as_deref(), agents_may_ask.as_deref())
    }
}

tool! {
    /// Say how freely an agent may see, change or remove a kind of thing, or
    /// call one of the app's other tools. One that is
    /// free may be made to ask or closed, one that asks may be closed or let
    /// run freely, and one that is the person's alone stays so.
    fn set_mark(
        store: &dyn Store,
        /// "see page", "change theme", "remove theme" and so on for a kind; else the tool's
        /// name, e.g. "start_session".
        tool: String,
        /// "freely", "asks" (each time) or "never".
        mark: String,
    ) -> Result<String, String> {
        let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
        may::mark(&mut preferences.marks, &tool, &mark)?;
        state::write(store, state::PREFERENCES, None, &preferences)?;
        let tool = may::as_marked(&tool);
        Ok(format!("{tool}: an agent does it {}", may::Marks::read(store).of(&tool).picked()))
    }
}

tool! {
    /// Have the system, or the browser, ask the person for one permission of
    /// the page Permissions; or open the system's settings, where it is
    /// taken back (the notices of a browser page: in the page itself). It
    /// gives none itself.
    fn permission(
        store: &dyn Store,
        /// The row's name on that page: "microphone", "speech-to-text",
        /// "notices" or "storage".
        what: String,
        /// "ask", or "settings".
        act: String,
    ) -> Result<String, String> {
        crate::permissions::act(&what, &act, crate::words::spoken(store))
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
    milliseconds_now() / 1000
}

/// As `seconds_now`, in milliseconds.
pub(crate) fn milliseconds_now() -> u64 {
    let since = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

// The workspace's tools (`workspace/act.rs` does what each says).
mod workspace;
mod arrange;
mod parts;
mod quests;
pub mod missions;
use arrange::PaneSize;

// Who may call each tool (`may.rs`), a model's call of one (`model.rs`),
// and a tool run on a store that keeps nothing (`trial.rs`).
pub mod may;
pub mod own;
pub mod model;
pub mod trial;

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
            assert_eq!(shown().pending, [("page", "notes".to_string(), "## content\n- label: Notes\n- button: Add\n".to_string())]);
            // The dashboard says so.
            let waits: Vec<String> = shown().data.records("notices").iter().map(|notice| notice.words("title").to_string()).collect();
            assert_eq!(waits, ["A change to notes (page) waits"]);
            // Still drawn as it was until the change is kept.
            assert_eq!(shown().shown.unwrap().fill(&Default::default()).nodes.len(), 1);
            assert_eq!(call(store, "discard_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: the change was dropped".into()));
            assert!(shown().pending.is_empty());
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "notes" })), Err("notes: no change waits".into()));

            save("## content\n- label: Notes\n- button: Add\n").unwrap();
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: changed".into()));
            assert_eq!(shown().shown.unwrap().fill(&Default::default()).nodes.len(), 2);

            assert!(call(store, "save_ui", json!({ "kind": "page", "name": "settings/keys", "text": "## content\n- label: A\n" })).is_err());
            // One the app ships is theirs to change, and to have back.
            assert!(call(store, "save_ui", json!({ "kind": "page", "name": "server", "text": "## content\n- label: A\n" })).unwrap().starts_with("server: this change waits"));
            assert_eq!(call(store, "confirm_ui", json!({ "kind": "page", "name": "server" })), Ok("server: changed".into()));
            assert_eq!(call(store, "remove", json!({ "kind": "page", "name": "server" })), Ok("server: as shipped again".into()));
            assert!(save("## content\n- nothing-like-it: A\n").is_err());
            assert!(shown().notes.is_empty(), "{:?}", shown().notes);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A change to any of the four that waits is a notice, and what its two
    /// buttons send is what the tools take.
    #[test]
    fn whatever_waits_is_a_notice_whose_buttons_keep_and_drop_it() {
        let store = Database::in_memory();
        let pet = call(&store, "share_ui", json!({ "kind": "pet", "name": "cat" })).unwrap();
        let pet = serde_json::from_str::<Value>(&pet).unwrap()["text"].as_str().unwrap().to_string();
        let four = [
            ("object", "Notes.\n\n## data\n- title: text\n".to_string()),
            ("component", "One.\n\n## layout\n- label: {title}\n".to_string()),
            ("page", "## content\n- label: A\n".to_string()),
            ("pet", pet),
        ];
        let waiting = || {
            let notices = state::load(&store, &[]).data.records("notices").to_vec();
            notices.iter().filter(|notice| notice.some("keep").is_some() && notice.some("drop").is_some()).map(|notice| json!({ "kind": notice.words("kind"), "name": notice.words("name"), "change": notice.words("change") })).collect::<Vec<Value>>()
        };
        for tool in ["confirm_ui", "discard_ui"] {
            let save = |before: &str| {
                for (kind, text) in &four {
                    call(&store, "save_ui", json!({ "kind": kind, "name": "mine", "text": format!("{before}{text}") })).unwrap();
                }
                waiting()
            };
            save("");
            // A press meant for the change before it, from another window say, comes late: it is not to this one.
            let late = save("At first.\n\n");
            let all = save(&format!("For {tool}.\n\n"));
            assert_eq!(all.iter().map(|one| one["kind"].as_str().unwrap()).collect::<Vec<_>>(), four.each_ref().map(|(kind, _)| *kind));
            for one in late {
                assert!(call(&store, tool, one).unwrap_err().contains("another change waits by now"));
            }
            assert_eq!(waiting(), all);
            for one in all {
                call(&store, tool, one).unwrap();
            }
            assert!(waiting().is_empty(), "{tool}");
        }
        // One that takes it away says so, and not that it shows from now on.
        for (kind, text) in &four {
            call(&store, "save_ui", json!({ "kind": kind, "name": "mine", "text": text })).unwrap();
            call(&store, "save_ui", json!({ "kind": kind, "name": "mine", "text": "" })).unwrap();
            let notices = state::load(&store, &[]).data.records("notices").to_vec();
            let words = ["title", "keep", "drop"].map(|value| notices[0].words(value).to_string());
            assert_eq!(words, [format!("Taking away mine ({kind}) waits"), "Take away".into(), "Leave it".into()]);
            assert!(notices[0].words("about").contains("gone for good"));
            assert_eq!(call(&store, "confirm_ui", waiting().remove(0)), Ok("mine: taken away".into()));
        }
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
                let stays = Err(format!("{page}: a page the app ships, so it is never taken away or renamed, and stays in the page list. What it shows can be changed; remove puts it back as shipped, which only the person does."));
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
            assert_eq!(listed.iter().position(|name| name == "settings"), Some(listed.len() - 6), "settings closes the list, with the five pages under it: {listed:?}");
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
            assert_eq!(state::load(store, &[]).pending, [("page", "dashboard".to_string(), mine.to_string())]);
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
            // One under another page stays as it ships.
            assert_eq!(
                call(store, "reset_page", json!({ "page": "settings/keys" })),
                Err("settings/keys: the app ships no page by that name that can be changed, so there is none to go back to; one you saved is changed with save, or taken away with remove.".into())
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
        assert_eq!(press("Count the lines"), Err("No model is kept, so a run has nothing to ask. Add one on the page Models, then start the run again.".into()));
        assert!(instances::all(&store, &mut Vec::new()).is_empty());
        assert_eq!(call(&store, "start_run", json!({ "words": "Count the lines" })), Err(dry_core::ui::LANGUAGES[0].say(dry_core::ui::word::TILES_NO_MODEL).into()));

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
        call(&store, "go_to", json!({ "to": "page:models" })).unwrap();
        assert_eq!(shown(), shows("models", "builder", "builder-2"));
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
        assert!(call(&store, "go_to", json!({ "to": "engine:nothing" })).unwrap_err().starts_with("nothing: not an engine there is (helper, builder, designer, coder)"));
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
                    // What need not be chosen is there, behind a press.
                    Element::Collapsible { open: false, holds, .. } => found(holds, empty, tiles, bare),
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
        assert_eq!(empty, ["Nothing that runs needs you", "No run yet", "No Linux machine runs"]);
        assert_eq!(bare, Vec::<String>::new(), "a grid with no tile and no words for it");
        // The three figures, and the app's four.
        assert_eq!(tiles, ["0", "0", "0", "Theme", "Font", "Pet", "State"]);
        // And the home page: its engine's tiles, and no run yet. (Of the pictures a run makes nothing is said before
        // there is one: most make none.)
        let (mut empty, mut tiles, mut bare) = (Vec::new(), Vec::new(), Vec::new());
        found(&loaded.ui.page("home").unwrap().fill(&loaded.data).nodes, &mut empty, &mut tiles, &mut bare);
        assert_eq!((empty, tiles, bare), (vec!["No run yet".to_string(), "Nothing was changed yet".to_string(), "No run is open".to_string(), "No artifact yet".to_string()], vec!["helper".to_string(), "builder".to_string(), "designer".to_string(), "coder".to_string()], vec!["home/content/9".to_string()]));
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
        fn agents(&self) -> Result<std::sync::Arc<dyn engine::Store>, String> {
            self.0.agents()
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
                "allow_answering",
                "allow_machine_network",
                "allow_opening_sessions",
                "allow_seeing_sessions",
                "allow_starting",
                "allow_typing",
                "answer_instance",
                "answer_mission",
                "attach_session",
                "begin_mission",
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
                "forget_mission",
                "go_on_with_mission",
                "go_to",
                "grant_device",
                "list",
                "list_components",
                "list_mcp",
                "look_at_models",
                "look_at_server",
                "missions",
                "move_tab",
                "only_this_pane",
                "open_in_terminal",
                "open_in_workspace",
                "open_next_waiting",
                "open_palette",
                "open_part",
                "open_quest",
                "open_running",
                "pair_device",
                "pair_with_server",
                "permission",
                "place_component",
                "read",
                "read_session",
                "remove",
                "remove_session",
                "resize_pane",
                "retry_instance",
                "run_made",
                "run_tool",
                "save",
                "save_data",
                "say_to_instance",
                "say_to_mission",
                "serve",
                "set",
                "set_agents_work",
                "set_mark",
                "set_preferences",
                "set_voice",
                "set_wallpaper",
                "shorten_instance",
                "show_done_quests",
                "show_tab",
                "show_tool",
                "split_pane",
                "start_instance",
                "start_run",
                "start_session",
                "stop_instance",
                "stop_kernel",
                "stop_mission",
                "stop_run",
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
        assert_eq!(call("open_running", json!({ "id": "helper-9" })), Err("helper-9: nothing that runs has that id (an instance's, e.g. helper-1, a session's, e.g. shell-1, or a task's)".into()));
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
        assert_eq!(save(json!({ "place": "nowhere", "values": {} })), Err("nowhere: not an object this app has (agents-work, app-tiles, app, artifacts, asked-model, asking-there, asks-first, builds, changed, connect, connection, counts, device-tiles, devices, earlier-pictures, ended-sessions, engine-runs, engine-tiles, engines, failure-tiles, far-server, far-sessions, fonts, home-engine, instance, instances, kernels, keys, languages, looked, loop-asks, loop-lines, loop-log, loop-opened, loop-places, loop-tabs, loops-asks, loops-done, loops-going, loops-said, low-powers, machine-tiles, marks, model-tiles, models, new-instance, new-run, newest-picture, notices, on-off, own-run, own-tools, own-ways, pages, pairing, palette, pane-empty, pane-tabs, panes, part-lines, part-open, part-text, part-values, permissions, pets, places, preferences, projects, question, reactions, remote-code, remote-phone, remote, run-tiles, running, server, session-kinds, session-place, session-tiles, session, sessions, speech-languages, speech-voices, starting, state, status, summary, themes, tokens, tool-marks, turns, variations, voice, waiting)".into()));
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
        assert!(said.starts_with("helper-1: kept, but it cannot start: No model to ask: add one on the page Models"), "{said}");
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
        assert!(call("answer_instance", json!({ "id": id, "answer": "yes", "call": "a" })).is_err(), "nor is one that says only which call");
        let question = &shown("question", "call")[0];
        assert_eq!(call("answer_instance", json!({ "id": id, "answer": "yes", "call": question })), Ok(format!("{id}: it may run")));
        assert!(shown("question", "asks").is_empty());
        assert_eq!(shown("instance", "doing"), ["Running terminal"]);

        // A wrong id changes nothing.
        assert_eq!(call("stop_instance", json!({ "id": "helper-9" })), Err("helper-9: no instance by that id".into()));
        // An endpoint file is checked before it is kept.
        assert!(call("save_model", json!({ "name": "far", "text": "## endpoint\n- api: telepathy\n" })).is_err());
        assert!(call("save_model", json!({ "name": "../far", "text": "" })).unwrap_err().contains("a model is named as its file is"));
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
        for shipped in dry_core::Theme::built_in() {
            let mut share: Value = serde_json::from_str(&call(&files, "share_theme", json!({ "theme": shipped.name })).unwrap()).unwrap();
            let name = format!("{} again", shipped.name);
            share["name"] = json!(name);
            for store in [&files as &dyn Store, &database] {
                assert_eq!(call(store, "save_theme", share.clone()).unwrap(), format!("{name}: made"));
                let folder = kinds::folder_for(&name).unwrap();
                let (made, _) = state::read_theme(store, &folder).unwrap();
                assert_eq!((made.name.as_str(), made.notes.len()), (name.as_str(), 0));
                assert_eq!(kinds::values_of(&made), kinds::values_of(&shipped), "{name}");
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
        assert_eq!(kinds::folder_for("Deep Ocean").unwrap(), "deep-ocean");
        assert_eq!(kinds::folder_for("  Hi -- there! 2 ").unwrap(), "hi-there-2");
        assert_eq!(kinds::folder_for("../../etc").unwrap(), "etc");
        assert_eq!(kinds::folder_for("Café").unwrap(), "caf");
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
        let glow = json!({ "variation": "dark", "token": "color-shine", "value": "#FFFFFF" });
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
                "[dark] color-shine: not a token this app supports".to_string(),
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
