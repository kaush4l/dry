//! desk.rs: the app's side of the chat's tools (`chat::desk`): what each wish means here.
//!
//! ```text
//!   app.create(page, notes, …) ─► save_ui ──┐
//!   app.update(theme, Sea, …)  ─► save_theme ┼─► tools/model.rs: may a model? must the person be asked?
//!   app.delete(projects, one)  ─► save_data ─┘        ├─ said ──► the words
//!   app.call(set_preferences, …) ────────────►        └─ asks ──► the chat shows it, with Allow and Refuse
//!   terminal.run(sh hello.sh) ──────────────────────► what is to be done in an instance (`sessions/work.rs`)
//!   screen.page(home, 390) ─────────────────────────► the picture to take (`picture.rs`)
//! ```
//!
//! Every change goes through the app's own tools, and through the one door a model's call of them
//! has. So nothing the person keeps to themself can be reached by a chat, and nothing is written
//! before they have said yes.

mod key;
#[cfg(all(test, not(target_family = "wasm")))]
mod talk;

use std::collections::BTreeMap;

use chat::{Wish, Work};
use dry_core::ui::{Data, Source, Ui, shipped_text};
use dry_core::Records;
use dry_core::engine::Heard;
use gpui::App;
use serde_json::{Value, json};

use crate::store::Store;
use crate::tools::model;
use crate::{state, tools, view};

/// What came of a wish.
pub enum Came {
    Said(Result<String, String>),
    /// The person is to be asked; the same wish is run again with their answer.
    Asks(Question),
    /// A picture is to be taken.
    Look(Shot),
    /// Something is to be done in an instance (`sessions/work.rs`).
    Work(Work),
}

/// What the person is shown before something is done.
#[derive(Clone)]
pub struct Question {
    pub tool: String,
    /// What would change, and what the tool is called with.
    pub shown: Value,
}

/// The picture asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum Shot {
    Viewport,
    WholePage { name: Option<String>, width: Option<f32> },
}

/// The kinds a person writes in Markdown, kept by `save_ui`.
const WRITTEN: [&str; 4] = ["page", "component", "object", "pet"];
const THEME: &str = "theme";
const ELEMENT: &str = "element";
const KEY: &str = "key";

/// Do a wish, or say what stands before it. `allowed`: what the person answered about it.
pub fn run(wish: &Wish, allowed: Option<bool>, cx: &mut App) -> Came {
    if let Wish::Instance(work) = wish {
        return Came::Work(work.clone());
    }
    let shot = match wish {
        Wish::Viewport => Some(Shot::Viewport),
        Wish::WholePage { name, width } => Some(Shot::WholePage { name: name.clone(), width: *width }),
        _ => None,
    };
    if let Some(shot) = shot {
        return look(shot, allowed, cx);
    }
    let came = crate::with_store(cx, |store| in_store(store, wish, allowed)).unwrap_or_else(|problem| Came::Said(Err(problem)));
    // What a tool wrote is shown at once, so a picture taken next shows it.
    if let (Came::Said(Ok(_)), Some(tool)) = (&came, writes(wish))
        && let Err(problem) = crate::show_change(&tool, cx)
    {
        return Came::Said(Err(format!("done, but not shown: {problem}")));
    }
    came
}

/// The tool a wish may write with, and what it is given; none for one that only reads.
fn writes(wish: &Wish) -> Option<(String, Value)> {
    match wish {
        Wish::Call { tool, with } => Some((tool.clone(), with.clone())),
        Wish::Create { .. } | Wish::Update { .. } | Wish::Delete { .. } => Some((String::new(), Value::Null)),
        _ => None,
    }
}

fn in_store(store: &dyn Store, wish: &Wish, allowed: Option<bool>) -> Came {
    let call = match wish {
        Wish::List { kind } => return Came::Said(list(store, one_of(kind))),
        Wish::Read { kind, name } => return Came::Said(read(store, one_of(kind), name)),
        Wish::Tools { about } => return Came::Said(Ok(model::listed(about))),
        Wish::Call { tool, with } => Ok((tool.clone(), with.clone())),
        Wish::Create { kind, name, text } => create(store, one_of(kind), name, text),
        Wish::Update { kind, name, text } => update(store, one_of(kind), name, text),
        Wish::Delete { kind, name } => delete(store, one_of(kind), name),
        Wish::Viewport | Wish::WholePage { .. } | Wish::Instance(_) => Err("not the store's to give".to_string()),
    };
    let (tool, with) = match call {
        Ok(call) => call,
        Err(why) => return Came::Said(Err(why)),
    };
    match model::called(store, &tool, with, allowed) {
        Heard::CameBack { words, failed: false } => Came::Said(Ok(words)),
        Heard::CameBack { words, failed: true } => Came::Said(Err(words)),
        Heard::Asks(call) => Came::Asks(Question { tool: call.name, shown: call.with }),
        _ => Came::Said(Err(format!("{tool}: gave nothing back"))),
    }
}

/// A kind as this file names it: `pages` and `Page` are `page`. An object's own name stays.
fn one_of(kind: &str) -> &str {
    let kind = kind.trim();
    let known = WRITTEN.into_iter().chain([THEME, KEY, ELEMENT]);
    known.into_iter().find(|known| kind.eq_ignore_ascii_case(known) || kind.eq_ignore_ascii_case(&format!("{known}s"))).unwrap_or(kind)
}

// ── Listing and reading ──────────────────────────────────────────────────

fn list(store: &dyn Store, kind: &str) -> Result<String, String> {
    let ui = state::ui(store, &mut Vec::new());
    let named = |section: &str| ui.describe()[section].as_object().map(|named| named.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let names = match kind {
        "" => return Ok(format!("Kinds: {}, {THEME}, {KEY}, {ELEMENT} (elements are only read).\nObjects whose records you may change: {}.", WRITTEN.join(", "), kept_objects(&ui).join(", "))),
        KEY => return Ok(key::list(store)),
        "page" => ui.pages().iter().map(|page| page.name.to_string()).collect(),
        "component" => named("components"),
        "object" => named("objects"),
        ELEMENT => named("elements"),
        "pet" => state::pet_names(store),
        THEME => state::read_themes(store).0.themes.iter().map(|theme| theme.name.clone()).collect(),
        object => {
            let records = records(store, &ui, object)?;
            if records.records(object).is_empty() {
                return Ok(format!("no {object} yet"));
            }
            return Ok(records.records(object).iter().map(|record| format!("{}: {}", record.id, record.values.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("\n"));
        }
    };
    Ok(names.join(", "))
}

fn read(store: &dyn Store, kind: &str, name: &str) -> Result<String, String> {
    if WRITTEN.contains(&kind) {
        return shared(&tools::call(store, "share_ui", json!({ "kind": kind, "name": name }))?, "text");
    }
    match kind {
        KEY => key::read(store, name),
        ELEMENT => shipped_text("elements", name).map(str::to_string).ok_or_else(|| format!("{name}: no element by that name; app.list(element) gives them")),
        THEME => {
            let theme: Value = serde_json::from_str(&tools::call(store, "share_theme", json!({ "theme": name }))?).map_err(|problem| problem.to_string())?;
            let line = |value: &Value| format!("{} {}: {}", value["variation"].as_str().unwrap_or_default(), value["token"].as_str().unwrap_or_default(), value["value"].as_str().unwrap_or_default());
            let lines: Vec<String> = theme["values"].as_array().into_iter().flatten().map(line).collect();
            match lines.is_empty() {
                true => Ok(format!("({name} has every value as the app ships it. app.read(theme, Terminal) shows the lines of a theme with values of its own.)")),
                false => Ok(lines.join("\n")),
            }
        }
        object => {
            let ui = state::ui(store, &mut Vec::new());
            let records = records(store, &ui, object)?;
            let record = records.records(object).iter().find(|record| record.id == name).ok_or_else(|| format!("{name}: no such record in {object}"))?;
            Ok(record.values.iter().map(|(name, words)| format!("{name}: {words}")).collect::<Vec<_>>().join("\n"))
        }
    }
}

/// One value of what a `share_` tool gives.
fn shared(json: &str, value: &str) -> Result<String, String> {
    let shared: Value = serde_json::from_str(json).map_err(|problem| problem.to_string())?;
    shared[value].as_str().map(str::to_string).ok_or_else(|| format!("nothing shared as {value}"))
}

/// The objects whose records are kept, not filled by the app as it runs.
fn kept_objects(ui: &Ui) -> Vec<&str> {
    ui.places().iter().filter(|place| !place.live).map(|place| place.name.as_str()).collect()
}

/// The records of `object`, those that ship and those kept. What the app fills itself is not
/// read here: among it is what only the person may see, such as a pairing code.
fn records(store: &dyn Store, ui: &Ui, object: &str) -> Result<Data, String> {
    if !kept_objects(ui).contains(&object) {
        return Err(format!("{object}: not a kind, nor an object whose records are kept. app.list() gives both."));
    }
    Ok(Data::new(ui, |place| state::read_or_new::<Records>(store, &state::data_name(place)).records))
}

// ── Making, changing, removing ───────────────────────────────────────────

type Call = Result<(String, Value), String>;

fn create(store: &dyn Store, kind: &str, name: &str, text: &str) -> Call {
    if read(store, kind, name).is_ok() {
        return Err(format!("{name}: there is a {kind} by that name; app.update changes it"));
    }
    save(store, kind, name, text)
}

fn update(store: &dyn Store, kind: &str, name: &str, text: &str) -> Call {
    // Why it cannot be read is why it cannot be changed: no such kind, or none by that name.
    read(store, kind, name)?;
    if text.trim().is_empty() {
        return Err("give its new text; app.delete removes one".to_string());
    }
    save(store, kind, name, text)
}

/// The tool that keeps one, and what it is given.
fn save(store: &dyn Store, kind: &str, name: &str, text: &str) -> Call {
    if WRITTEN.contains(&kind) {
        return Ok(("save_ui".to_string(), json!({ "kind": kind, "name": name, "text": text })));
    }
    match kind {
        ELEMENT => Err("an element is drawn by the app's own code, so none is made or changed here. Write a component.".to_string()),
        KEY => key::bound(store, name, text),
        THEME => Ok(("save_theme".to_string(), json!({ "name": name, "values": theme_values(text)? }))),
        object => Ok(("save_data".to_string(), json!({ "place": object, "id": name, "values": pairs(text)? }))),
    }
}

fn delete(store: &dyn Store, kind: &str, name: &str) -> Call {
    read(store, kind, name)?;
    match kind {
        ELEMENT => Err("an element is drawn by the app's own code, so none is removed here".to_string()),
        KEY => key::unbound(store, name),
        THEME => Ok(("remove_theme".to_string(), json!({ "theme": name }))),
        kind if WRITTEN.contains(&kind) => Ok(("save_ui".to_string(), json!({ "kind": kind, "name": name, "text": "" }))),
        object => Ok(("save_data".to_string(), json!({ "place": object, "id": name }))),
    }
}

/// A theme's text: one value a line, `dark color-accent: #112233`.
fn theme_values(text: &str) -> Result<Vec<Value>, String> {
    let read = |(line, value): (String, String)| {
        let (variation, token) = line.split_once(' ').ok_or_else(|| format!("{line}: write the variation, then the token: dark color-accent: #112233"))?;
        Ok(json!({ "variation": variation, "token": token.trim(), "value": value }))
    };
    pairs(text)?.into_iter().map(read).collect()
}

/// `name: words` lines, with or without a list's dash.
fn pairs(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut pairs = BTreeMap::new();
    for line in text.lines().map(|line| line.trim().trim_start_matches("- ")).filter(|line| !line.is_empty()) {
        let (name, words) = line.split_once(':').ok_or_else(|| format!("`{line}` is not `value: words`"))?;
        pairs.insert(name.trim().to_string(), words.trim().to_string());
    }
    Ok(pairs)
}

// ── Looking ──────────────────────────────────────────────────────────────

/// What a page may hold that only the person has seen: a terminal's screen, and the code or
/// picture that lets another device in. As a page read says them: its elements, those of the
/// components on it too, and the objects they show.
const PRIVATE: [&str; 5] = ["element: \"terminal\"", "element: \"workspace\"", "element: \"qr\"", "object: \"pairing\"", "object: \"remote-code\""];

/// The picture may be taken, unless its page may show what is the person's own: then they are asked.
fn look(shot: Shot, allowed: Option<bool>, cx: &App) -> Came {
    let name = match &shot {
        Shot::WholePage { name: Some(name), .. } => name.clone(),
        _ => cx.global::<view::CurrentSource>().0.name.to_string(),
    };
    let private = match cx.global::<view::CurrentUi>().ui.page(&name) {
        Ok(page) => is_private(page),
        Err(why) => return Came::Said(Err(why)),
    };
    if private && allowed != Some(true) {
        let shown = json!({ "does": format!("Takes a picture of the page {name} for the model to see. What a terminal shows, or a pairing code, may be in it.") });
        return Came::Asks(Question { tool: "screen".to_string(), shown });
    }
    Came::Look(shot)
}

fn is_private(page: &Source) -> bool {
    let read = format!("{page:?}");
    PRIVATE.iter().any(|held| read.contains(held))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;

    fn wish(kind: &str, name: &str, text: &str) -> [Wish; 5] {
        let (kind, name, text) = (kind.to_string(), name.to_string(), text.to_string());
        [
            Wish::List { kind: kind.clone() },
            Wish::Read { kind: kind.clone(), name: name.clone() },
            Wish::Create { kind: kind.clone(), name: name.clone(), text: text.clone() },
            Wish::Update { kind: kind.clone(), name: name.clone(), text },
            Wish::Delete { kind, name },
        ]
    }

    fn said(store: &dyn Store, wish: &Wish) -> Result<String, String> {
        match in_store(store, wish, None) {
            Came::Said(said) => said,
            Came::Asks(question) => Err(format!("asks: {}", question.tool)),
            Came::Look(shot) => Err(format!("looks: {shot:?}")),
            Came::Work(work) => Err(format!("works: {work:?}")),
        }
    }

    /// Asks first, then does it once the person has said yes.
    fn done(store: &dyn Store, wish: &Wish) -> String {
        assert!(matches!(in_store(store, wish, None), Came::Asks(_)), "{wish:?} was not asked about: {:?}", said(store, wish));
        match in_store(store, wish, Some(true)) {
            Came::Said(said) => said.unwrap(),
            _ => panic!("{wish:?}: asked again"),
        }
    }

    /// Each kind goes through its whole life: made, read back as it was given, changed, removed.
    #[test]
    fn each_kind_is_made_read_changed_and_removed_each_after_a_yes() {
        let store = Database::in_memory();
        let page = |words: &str| format!("Notes.\n\n## content\n- label: {words}\n");
        let lives = [
            ("page", "notes", page("One"), page("Two")),
            ("object", "notes", "A note.\n\n## data\n- title: text\n".to_string(), "A short note.\n\n## data\n- title: text\n- about: text, optional\n".to_string()),
            ("theme", "Deep Sea", "dark color-accent: #112233".to_string(), "dark color-accent: #445566".to_string()),
            ("key", "cmd-e", "- cmd-e: set-preferences\n  - page: home".to_string(), "- cmd-e: open-palette".to_string()),
            ("projects", "mine", "title: Mine".to_string(), "title: Mine again".to_string()),
        ];
        for (kind, name, first, second) in lives {
            let [_, read, create, _, _] = wish(kind, name, &first);
            let [list, _, _, update, delete] = wish(kind, name, &second);
            assert!(said(&store, &update).is_err(), "{kind}: nothing to change yet");
            done(&store, &create);
            assert_eq!(said(&store, &read).unwrap().trim(), first.trim(), "{kind}");
            assert!(said(&store, &create).unwrap_err().contains("app.update"), "{kind}");
            assert!(said(&store, &list).unwrap().contains(name), "{kind}");
            done(&store, &update);
            assert_eq!(said(&store, &read).unwrap().trim(), second.trim(), "{kind}");
            done(&store, &delete);
            assert!(said(&store, &read).is_err(), "{kind}: still there");
        }
    }

    #[test]
    fn a_no_writes_nothing_and_the_persons_own_is_never_asked_about() {
        let store = Database::in_memory();
        let [_, read, create, ..] = wish("page", "notes", "Notes.\n\n## content\n- label: One\n");
        assert!(matches!(in_store(&store, &create, Some(false)), Came::Said(Err(_))));
        assert!(said(&store, &read).is_err());
        let own = Wish::Call { tool: "allow_typing".into(), with: json!({ "answer": "yes" }) };
        assert!(said(&store, &own).unwrap_err().contains("the person's own"));
        // What the app fills itself holds pairing codes and addresses.
        for object in ["pairing", "server"] {
            assert!(said(&store, &Wish::List { kind: object.into() }).unwrap_err().contains("not a kind"), "{object}");
        }
    }

    #[test]
    fn a_mistake_is_said_before_the_person_is_asked() {
        let store = Database::in_memory();
        let [_, _, broken, ..] = wish("page", "notes", "Notes.\n\n## content\n- marquee: One\n");
        assert!(said(&store, &broken).unwrap_err().contains("`marquee`: not an element"));
        let [_, _, theme, ..] = wish("theme", "Sea", "color-accent: #112233");
        assert!(said(&store, &theme).unwrap_err().contains("write the variation, then the token"));
        let [_, _, element, ..] = wish("elements", "marquee", "x");
        assert!(said(&store, &element).unwrap_err().contains("Write a component"));
    }

    #[test]
    fn a_page_that_may_show_a_terminal_or_a_code_is_private() {
        let ui = Ui::shipped();
        let private: Vec<&str> = ui.pages().iter().filter(|page| is_private(page)).map(|page| &*page.name).collect();
        for page in ["server", "settings/pairing", "workspace"] {
            assert!(private.contains(&page), "{page} not in {private:?}");
        }
        for page in ["home", "chat", "settings", "dashboard"] {
            assert!(!private.contains(&page), "{page}");
        }
    }

    /// Every example the skill gives is called as a model would call it, by a person who says yes.
    #[test]
    fn every_example_of_the_skill_app_change_can_be_done() {
        let skill = include_str!("../../chat/shipped/skills/app-change.md");
        let (desk, mut wishes) = chat::desk::desk();
        let app = chat::desk::app(&desk);
        let store = Database::in_memory();
        let mut done = Vec::new();
        for example in skill.split("```\n").skip(1).step_by(2) {
            // A call starts a line; the lines up to the next are its text.
            for call in example.replace("\napp.", "\n\u{0}app.").split('\u{0}') {
                let (name, input) = engine::tool::split_call(call.trim()).unwrap_or_else(|| panic!("no call: {call}"));
                let part = app.parts.iter().find_map(|part| match part {
                    engine::Part::Tool(tool) if format!("app.{}", tool.name) == name => Some(tool.call.clone()),
                    _ => None,
                });
                let _asked = part.unwrap_or_else(|| panic!("{name}: no such tool"))(&input);
                let Ok(chat::Request { wish, .. }) = wishes.try_recv() else { panic!("not a wish: {call}") };
                let Came::Said(said) = in_store(&store, &wish, Some(true)) else { panic!("asks again: {call}") };
                done.push(said.unwrap_or_else(|why| panic!("{call}\n{why}")));
            }
        }
        assert_eq!(done.len(), 11, "{done:#?}");
        assert_eq!(read(&store, "key", "cmd-e").unwrap(), "- cmd-e: set-preferences\n  - page: notes");
        let preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
        let (look, _) = state::read_themes(&store).0.with_preferences(&preferences, &[]);
        assert_eq!(look.picture(dry_core::id::PICTURE_BACKGROUND).unwrap().as_str(), "drawing-1");
    }

    /// The rest of the person's keys stays, and a chord of the app's own is taken away by theirs.
    #[test]
    fn one_key_is_changed_and_the_others_stay() {
        let store = Database::in_memory();
        store.write_bytes(crate::keys::FILE, b"Mine.\n\n## keys\n- cmd-e: set-preferences\n  - page: home\n- cmd-y: open-palette\n").unwrap();
        let [_, _, _, update, _] = wish("key", "cmd-e", "open_palette");
        done(&store, &update);
        assert_eq!(state::read_text(&store, crate::keys::FILE).unwrap().unwrap(), "Mine.\n\n## keys\n- cmd-y: open-palette\n- cmd-e: open-palette\n");
        let [_, _, _, _, delete] = wish("keys", "cmd-j", "");
        done(&store, &delete);
        assert!(read(&store, "key", "cmd-j").is_err() && read(&store, "key", "cmd-y").is_ok());
        let [_, _, _, persons, _] = wish("key", "cmd-y", "- cmd-y: allow-typing\n  - answer: yes");
        assert!(said(&store, &persons).unwrap_err().contains("the person's own"));
    }

    /// What the chat's model makes of plain requests, with a person who says yes to all of them.
    /// Needs the model's server: `cargo test -p dry the_local_model -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks the model on this machine"]
    fn the_local_model_makes_reads_changes_and_removes_what_it_is_asked_to() {
        type Holds = fn(&dyn Store) -> bool;
        let asked: [(&str, Holds); 5] = [
            ("Make a new page called notes with a title and one button that opens the settings page.", |store| read(store, "page", "notes").is_ok_and(|text| text.contains("settings"))),
            ("Add a project: title Boat, about Sails on the lake.", |store| list(store, "projects").is_ok_and(|all| all.contains("Boat"))),
            ("Make a dark theme called Deep Sea with a teal accent colour.", |store| read(store, THEME, "Deep Sea").is_ok_and(|text| text.contains("color-accent"))),
            ("Which pages are there?", |_| true),
            ("Remove the page notes.", |store| read(store, "page", "notes").is_err()),
        ];
        let store = Database::in_memory();
        let mut failed = Vec::new();
        for (words, holds) in asked {
            println!("\n━━ {words}");
            let sent = talk::Talk::new(&store).say("chat", words);
            for (what, text) in sent.steps.iter().filter(|(what, _)| what != "prompt" && what != "picture") {
                println!("  {what}: {}", text.replace('\n', "\n      "));
            }
            println!("  → {:?}", sent.reply);
            if sent.reply.is_err() || !holds(&store) {
                failed.push(words);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }

    /// What it answers when elements serve, and when words do, through the engine's own format.
    /// `cargo test -p dry the_local_model_shows -- --ignored --nocapture`.
    #[test]
    #[ignore = "asks the model on this machine"]
    fn the_local_model_shows_elements_where_they_serve_and_plain_words_elsewhere() {
        let asked = [
            ("Let me set the volume from 0 to 10 with a slider.", "slider"),
            ("Draw me a small red circle as a picture.", "image"),
            ("Compare tea and coffee in a table: caffeine, and when to drink it.", "table"),
            ("Ask me which of three pizza sizes I want.", "button"),
            ("Give me a little form: my name, and whether I want the newsletter.", "input"),
            ("Say hello.", ""),
            ("Why is the sky blue? In two sentences.", ""),
        ];
        let store = Database::in_memory();
        let mut failed = Vec::new();
        for (words, element) in asked {
            let sent = talk::Talk::new(&store).say("chat", words);
            let sent_back = sent.steps.iter().filter(|(_, text)| text.contains("send it back")).map(|(_, text)| text.as_str()).collect::<Vec<_>>();
            println!("\n━━ {words}\n{sent_back:#?}\n{}", sent.reply.clone().unwrap_or_else(|problem| format!("STOPPED: {problem}")));
            let reply = sent.reply.ok().and_then(|text| crate::genui::read(&text).ok());
            let holds = reply.is_some_and(|reply| reply.is_plain() == element.is_empty() && reply.text().contains(&format!("- {element}")) | element.is_empty());
            if !holds {
                failed.push(words);
            }
        }
        assert!(failed.is_empty(), "{failed:?}");
    }
}
