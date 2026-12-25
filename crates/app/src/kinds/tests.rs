//! Every kind through its whole life, by the example in its declaration.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;
use crate::store::{Database, Files};
use crate::tools;

/// A folder of a test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(test: &str) -> Folder {
        let folder = std::env::temp_dir().join(format!("dry-kinds-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Folder(folder)
    }

    /// Every file in it, with what it holds.
    fn files(&self) -> BTreeMap<PathBuf, String> {
        let mut files = BTreeMap::new();
        let mut folders = vec![self.0.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                match entry.path().is_dir() {
                    true => folders.push(entry.path()),
                    false => drop(files.insert(entry.path(), String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap()).to_string())),
                }
            }
        }
        files
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The address the example of a kind has, without a key.
fn address_of(kind: &Kind) -> String {
    // (A record is pointed at by its object: `projects/example`.)
    if kind.example.name.contains('/') { kind.example.name.to_string() } else { format!("{}/{}", kind.name, kind.example.name) }
}

/// The kind and the name `save` takes for it.
fn named_for(kind: &Kind) -> (String, String) {
    let address = address_of(kind);
    let (kind, name) = address.split_once('/').unwrap();
    (kind.to_string(), name.to_string())
}

fn call(store: &dyn Store, tool: &str, with: Value) -> Result<String, String> {
    tools::call(store, tool, with)
}

fn save(store: &dyn Store, kind: &Kind, text: &str) -> Result<String, String> {
    let (of, name) = named_for(kind);
    call(store, "save", json!({ "kind": of, "name": name, "text": text }))
}

fn read_back(store: &dyn Store, kind: &Kind) -> Result<String, String> {
    call(store, "read", json!({ "address": address_of(kind) }))
}

fn listed(store: &dyn Store, kind: &Kind) -> Vec<String> {
    let object = named_for(kind).0;
    (kind.list)(store, if kind.name == "record" { &object } else { "" }).unwrap().into_iter().map(|(name, _)| name).collect()
}

/// What is wrong in this state, as the app says it when it reads all of it again.
fn notes(store: &dyn Store) -> Vec<String> {
    state::load(store, &[]).notes
}

#[test]
fn every_kind_lives_from_its_example_on_files_and_on_the_database() {
    let folder = Folder::new("life");
    let (files, database) = (Files::new(&folder.0), Database::in_memory());
    for store in [&files as &dyn Store, &database] {
        for kind in &EVERY {
            let about = |what: &str| format!("{} {what}", kind.name);
            // What ships is there, and can be read.
            for name in (kind.ships)() {
                let thing = (kind.read)(store, &name).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
                assert!(!thing.text.is_empty() || !thing.note.is_empty(), "{}", about(&name));
            }
            assert!(call(store, "list", json!({ "kind": named_for(kind).0 })).is_ok(), "{}", about("listed"));
            let example = &kind.example;
            // A call it has not is refused, in words that say which it has.
            for (does, with) in [(Save, json!({ "kind": kind.name, "name": "x", "text": "x: y" })), (Set, json!({ "address": format!("{}/x#y", kind.name), "value": "z" })), (Remove, json!({ "kind": kind.name, "name": "x" }))] {
                if !kind.calls.contains(&does) {
                    let tool = CALLS.iter().find(|(_, one)| *one == does).unwrap().0;
                    assert!(call(store, tool, with).unwrap_err().contains("It has list, read"), "{}", about(tool));
                }
            }

            let ships = (kind.read)(store, example.name).ok().map(|thing| thing.text);
            let (clean, there) = (notes(store), listed(store, kind));
            if kind.calls.contains(&Save) {
                assert!(save(store, kind, example.wrong).is_err(), "{}", about("with a mistake"));
                assert_eq!(read_back(store, kind).ok(), ships, "{}", about("with a mistake was kept"));
                save(store, kind, example.text).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
                assert_eq!(read_back(store, kind).unwrap().trim(), example.text.trim(), "{}", about("read back"));
                let name = named_for(kind).1;
                assert!(name.is_empty() || listed(store, kind).contains(&name), "{}: {:?}", about("not listed"), listed(store, kind));
                assert_eq!(notes(store), clean, "{}", about("read again by the app"));
            }
            if let Some((key, value, wrong)) = example.key {
                let address = if key.is_empty() { address_of(kind) } else { format!("{}#{key}", address_of(kind)) };
                let set = |value: Option<&str>| call(store, "set", json!({ "address": address, "value": value }));
                let value_now = || call(store, "read", json!({ "address": address }));
                set(Some(value)).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
                assert_eq!(value_now().unwrap(), value, "{}", about("set"));
                if !wrong.is_empty() {
                    assert!(set(Some(wrong)).is_err(), "{}", about("set to what it cannot be"));
                    assert_eq!(value_now().unwrap(), value, "{}", about("set to what it cannot be was kept"));
                }
            }
            if kind.calls.contains(&Remove) {
                let (of, name) = named_for(kind);
                let said = call(store, "remove", json!({ "kind": of, "name": name })).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
                // (A change to one that is there waits, for these.)
                if said.contains("waits") {
                    assert!(read_back(store, kind).is_ok(), "{}", about("went before it was confirmed"));
                    call(store, "confirm_ui", json!({ "kind": of, "name": name })).unwrap();
                }
                assert_eq!(read_back(store, kind).ok(), ships, "{}", about("is still there"));
                assert_eq!(listed(store, kind), there, "{}", about("is still listed"));
                assert!(call(store, "remove", json!({ "kind": of, "name": name })).is_err(), "{}", about("taken away twice"));
                assert_eq!(notes(store), clean, "{}", about("left something behind"));
            }
        }
    }
}

/// Where a kind is kept as text, one value set changes its line and no other: what the person wrote beside
/// it stays, in its place.
#[test]
fn one_value_set_changes_one_line_and_the_comments_stay() {
    for kind in EVERY.iter().filter(|kind| kind.calls.contains(&Set)) {
        let folder = Folder::new(&format!("line-{}", kind.name));
        let store = Files::new(&folder.0);
        let (key, value, _) = kind.example.key.unwrap();
        // The file as it is before: the example, or for one that is only set, any other value.
        if kind.calls.contains(&Save) {
            save(&store, kind, kind.example.text).unwrap();
        } else {
            call(&store, "set_preferences", json!({ "page": "home", "saving": "on" })).unwrap();
        }
        let (file, text) = folder.files().into_iter().find(|(file, _)| file.extension().is_some_and(|extension| extension == "md")).expect("it is kept in Markdown");
        // The person's own words, above, beside and below. (Between two `---` a line is a value, or nothing.)
        let text = match text.strip_prefix("---\n") {
            Some(rest) => format!("---\n\n{}", rest.replacen(": ", ":   ", 1)),
            None => {
                let first = text.lines().find(|line| line.starts_with("- ")).unwrap().to_string();
                format!("{}\n<!-- the last words are mine -->\n", text.replacen(&first, &format!("<!-- mine -->\n{first}"), 1).trim_end())
            }
        };
        std::fs::write(&file, &text).unwrap();

        let (address, value) = if key.is_empty() { ("preference/page".to_string(), "gallery") } else { (format!("{}#{key}", address_of(kind)), value) };
        call(&store, "set", json!({ "address": address, "value": value })).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
        let after = std::fs::read_to_string(&file).unwrap();
        let (before, after): (Vec<&str>, Vec<&str>) = (text.lines().collect(), after.lines().collect());
        assert_eq!(before.len(), after.len(), "{}:\n{}", kind.name, after.join("\n"));
        let changed: Vec<(&&str, &&str)> = before.iter().zip(&after).filter(|(before, after)| before != after).collect();
        assert!(changed.len() == 1 && changed[0].1.contains(value), "{}: {changed:?}", kind.name);
    }
}

/// The names of what stands in a folder of the project, without `.md`; of a folder in it, `settings/pairing`.
fn shipped_in(folder: &str) -> BTreeSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(folder);
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        match name.strip_suffix(".md") {
            Some(name) => drop(names.insert(name.to_string())),
            None if entry.path().is_dir() && folder == "ui/pages" => names.extend(shipped_in(&format!("{folder}/{name}")).into_iter().map(|page| format!("{name}/{page}"))),
            // (What the engines' files are made of, by the build.)
            None if folder == "engines" => {}
            None => drop(names.insert(name)),
        }
    }
    names
}

#[test]
fn every_shipped_file_is_in_the_app_and_in_the_list() {
    let folders = [
        ("agent", "crates/chat/shipped/agents"), ("role", "crates/chat/shipped/roles"), ("skill", "crates/chat/shipped/skills"), ("artifact", "crates/chat/shipped/artifacts"),
        ("phase", "crates/chat/shipped/phases"), ("response", "crates/chat/shipped/responses"), ("cycle", "crates/chat/shipped/cycles"), ("shape", "crates/chat/shipped/shapes"), ("engine", "engines"),
        ("page", "ui/pages"), ("component", "ui/components"), ("object", "ui/objects"), ("element", "ui/elements"), ("pet", "pets"), ("theme", "themes"), ("model", "models"), ("word", "ui/words"),
    ];
    let store = Database::in_memory();
    for (kind, folder) in folders {
        let kind = named(kind).0;
        // (`models/server.md` says what can be set of any that a server answers for; it is none itself.)
        let shipped_in = |folder: &str| shipped_in(folder).into_iter().filter(|name| (kind.name, name.as_str()) != ("model", "server")).collect::<BTreeSet<_>>();
        let plain = |names: Vec<String>| names.into_iter().map(|name| if kind.name == "theme" { dry_core::plain(&name) } else { name }).collect::<BTreeSet<_>>();
        assert_eq!(plain((kind.ships)()), shipped_in(folder), "{}", kind.name);
        assert_eq!(plain(listed(&store, kind)), shipped_in(folder), "{}", kind.name);
    }
    for object in shipped_in("ui/data") {
        let ids: BTreeSet<String> = shipped_in(&format!("ui/data/{object}")).into_iter().map(|id| format!("{object}/{id}")).collect();
        let ships: BTreeSet<String> = (named(&object).0.ships)().into_iter().filter(|name| name.starts_with(&format!("{object}/"))).collect();
        assert!(!ids.is_empty() && ids == ships, "{object}: {ids:?} {ships:?}");
    }
    // Those that are one file each.
    let (keys, prompt) = (include_str!("../../../../ui/keys.md"), include_str!("../../../../ui/prompt.md"));
    assert!((named("key").0.ships)().iter().all(|chord| keys.contains(&format!("- {chord}:"))));
    assert_eq!((named("prompt").0.read)(&store, "").unwrap().text, prompt);
    // And no kind is without a place in this test: the one left is the person's alone.
    let tested: Vec<&str> = folders.iter().map(|(kind, _)| *kind).chain(["key", "prompt", "record"]).collect();
    assert_eq!(EVERY.iter().map(|kind| kind.name).filter(|name| !tested.contains(name)).collect::<Vec<_>>(), ["preference"]);
}

#[test]
fn every_kind_outlives_a_copy_of_the_state_between_the_two_stores() {
    let (first, second) = (Folder::new("copy-from"), Folder::new("copy-back"));
    // (As `--copy-to` has it: the database is beside the files. What the chat keeps is in a folder of its own
    // there, which both have, so nothing of it is copied, and a state elsewhere has not got it.)
    let files = Files::new(&first.0);
    std::fs::create_dir_all(&first.0).unwrap();
    let (database, back) = (Database::open(&first.0.join(state::DATABASE)).unwrap(), Files::new(&second.0));
    let made: Vec<&Kind> = EVERY.iter().filter(|kind| kind.calls.iter().any(|does| [Save, Set].contains(does))).collect();
    for kind in &made {
        if kind.calls.contains(&Save) {
            save(&files, kind, kind.example.text).unwrap();
        } else {
            call(&files, "set", json!({ "address": address_of(kind), "value": kind.example.key.unwrap().1 })).unwrap();
        }
    }
    state::copy(&files, &database).unwrap();
    state::copy(&database, &back).unwrap();
    for kind in made {
        for store in [&database as &dyn Store, &back].into_iter().take(if kind.kept.starts_with("chat/") { 1 } else { 2 }) {
            assert_eq!(read_back(store, kind), read_back(&files, kind), "{}", kind.name);
            assert_ne!(read_back(store, kind).ok(), read_back(&Database::in_memory(), kind).ok(), "{}: as it ships", kind.name);
        }
    }
}

/// The names of the mistakes there can be in a declaration.
#[test]
fn every_declaration_is_whole() {
    let names: BTreeSet<&str> = EVERY.iter().map(|kind| kind.name).collect();
    assert_eq!(names.len(), EVERY.len(), "a kind is declared twice");
    assert_eq!(EVERY.last().unwrap().name, "record", "a name that is no kind's is an object's");
    let ui = dry_core::ui::Ui::shipped();
    for kind in &EVERY {
        assert!(![kind.name.to_string(), format!("{}s", kind.name)].iter().any(|name| ui.place(name).is_ok_and(|place| !place.live)), "{}: an object with records has that name", kind.name);
        assert!(!kind.about.is_empty() && kind.calls.starts_with(&[List, Read]), "{}", kind.name);
        assert_eq!(kind.kept.is_empty(), kind.calls.len() == 2, "{}: kept only where it can be written", kind.name);
        assert_eq!(kind.example.key.is_some(), kind.calls.contains(&Set), "{}", kind.name);
        assert_eq!(kind.example.text.is_empty(), !kind.calls.contains(&Save), "{}", kind.name);
        // The one that is set by a tool of its own is not saved, so no plan of its is ever asked for.
        assert!(kind.set_by.is_none() || !kind.calls.contains(&Save), "{}", kind.name);
    }
    for (old, _, marks) in OLD {
        assert!(tools::entry(old).is_some(), "{old}");
        for mark in marks {
            let (verb, kind) = mark.split_once(' ').unwrap();
            assert!(["see", "change", "remove"].contains(&verb) && EVERY.iter().any(|one| one.name == kind), "{mark}");
        }
    }
}

#[test]
fn an_address_is_taken_apart_and_a_kind_is_known_by_either_number() {
    assert_eq!(address("theme/Deep Sea#dark.color-accent"), ("theme", "Deep Sea", Some("dark.color-accent")));
    assert_eq!(address("page/settings/pairing"), ("page", "settings/pairing", None));
    assert_eq!(address("prompt"), ("prompt", "", None));
    assert_eq!(address("key/cmd-#"), ("key", "cmd-#", None));
    assert_eq!((named("Pages").0.name, named("projects").0.name, named("projects").1), ("page", "record", Some("projects")));
}

/// A theme's pictures are told by name and size; their bytes only to who asks for them, and then as save
/// takes them.
#[test]
fn a_themes_pictures_are_named_with_their_size_and_given_only_when_asked_for() {
    use base64::Engine;
    let store = Database::in_memory();
    let bytes = include_bytes!("../../../../themes/cat/pebbles-dark.jpg").to_vec();
    let sea = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let lines = "dark picture-background: sea".to_string();
    call(&store, "save", json!({ "kind": "theme", "name": "Sea", "text": lines, "files": { "sea.jpg": sea } })).unwrap();
    let said = call(&store, "read", json!({ "address": "theme/Sea" })).unwrap();
    assert_eq!(said, format!("{lines}\n(Beside it: sea.jpg, {} bytes)", bytes.len()));
    let mut whole: Value = serde_json::from_str(&call(&store, "read", json!({ "address": "theme/Sea", "with_files": "yes" })).unwrap()).unwrap();
    assert_eq!(whole["files"]["sea.jpg"], sea);
    whole["name"] = json!("Lake");
    assert_eq!(call(&store, "save", whole), Ok("Lake: made".into()));
    assert_eq!(state::read_theme(&store, "lake").map(|(theme, _)| theme.pictures().len()), Some(1));
    assert_eq!(store.read_bytes("themes/lake/sea.jpg").unwrap().unwrap(), bytes);
    // What a model reads is the same: an agent's own program or a chat's.
    let wish = chat::Wish::Read { kind: "theme".into(), name: "Sea".into() };
    assert!(crate::desk::asked_in(&store, &wish).is_none());
}

/// What uses a thing is said, and it stays; what the app ships stays too.
#[test]
fn what_is_used_or_shipped_is_not_taken_away() {
    let store = Database::in_memory();
    let remove = |kind: &str, name: &str| call(&store, "remove", json!({ "kind": kind, "name": name }));
    for (kind, name) in [("theme", "Terminal"), ("component", "project-card"), ("object", "projects"), ("pet", "cat"), ("page", "gallery")] {
        assert!(remove(kind, name).unwrap_err().contains("the app ships; it stays"), "{kind}: {:?}", remove(kind, name));
    }
    // (A pinned page goes back to the one that ships.)
    assert_eq!(remove("page", "home"), Ok("home: already as shipped".into()));
    save(&store, named("object").0, named("object").0.example.text).unwrap();
    save(&store, named("component").0, named("component").0.example.text).unwrap();
    call(&store, "save", json!({ "kind": "page", "name": "example", "text": "An example.\n\n## content\n- grid\n  - example-card: projects\n" })).unwrap();
    // The person's own page draws with it: said at once, though a page's change would wait.
    let why = remove("component", "example-card").and_then(|waits| if waits.contains("it breaks") { Err(waits) } else { Ok(waits) }).unwrap_err();
    assert!(why.contains("pages/example.md"), "{why}");
    save(&store, named("model").0, named("model").0.example.text).unwrap();
    call(&store, "start_instance", json!({ "model": "example" })).unwrap();
    assert!(remove("model", "example").unwrap_err().contains("the instance helper-1 asks it"));
    assert!(read_back(&store, named("model").0).is_ok());
}

/// Files people have from before name the tools there were for one kind each: they go on working.
#[test]
fn the_old_names_go_on_in_a_page_a_route_and_a_keys_file() {
    let store = Database::in_memory();
    let page = "Themes.\n\n## api\n- night: save-theme\n  - name: Night\n\n## content\n- button: Make it\n  - call: themes/night\n- button: Gone\n  - call: remove-theme\n    - theme: Night\n- button: Mine\n  - call: add-command-model\n    - name: mine\n    - command: ls\n";
    call(&store, "save_ui", json!({ "kind": "page", "name": "themes", "text": page })).unwrap();
    call(&store, "save_keys", json!({ "text": "Mine.\n\n## keys\n- cmd-j: save-theme\n  - name: Night\n- cmd-y: reset-page\n  - page: home\n" })).unwrap();
    assert!(notes(&store).is_empty(), "{:?}", notes(&store));
    assert_eq!(call(&store, "themes/night", json!({})), Ok("Night: made".into()));
    assert_eq!(call(&store, "remove_theme", json!({ "theme": "Night" })), Ok("Night: removed".into()));
    assert!(call(&store, "add_command_model", json!({ "name": "mine", "command": "ls" })).is_ok());
    assert_eq!(call(&store, "read", json!({ "address": "model/mine#command" })), Ok("ls".into()));
    // They are listed nowhere, and none has a word of its own about what it does not do any more.
    assert!(OLD.iter().filter(|(_, is_hidden, _)| *is_hidden).all(|(old, ..)| !tools::list().iter().any(|tool| tool.name == *old)));
}

/// The theme a person begins from can be read: the words on its buttons stand out from them, in both variations.
#[test]
fn the_example_theme_can_be_read_on_its_buttons() {
    let store = Database::in_memory();
    let theme = EVERY.iter().find(|kind| kind.name == "theme").unwrap();
    save(&store, theme, theme.example.text).unwrap();
    let light = |variation: &str, token: &str| {
        let colour = call(&store, "read", json!({ "address": format!("theme/Example#{variation}.{token}") })).unwrap();
        let part = |at: usize| f64::from(u8::from_str_radix(&colour.trim().trim_matches('"')[at..at + 2], 16).unwrap()) / 255.;
        let line = |part: f64| if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) };
        0.2126 * line(part(1)) + 0.7152 * line(part(3)) + 0.0722 * line(part(5))
    };
    for variation in ["dark", "light"] {
        for under in ["color-accent", "color-accent-hover"] {
            let (one, other) = (light(variation, under), light(variation, "color-on-accent"));
            let contrast = (one.max(other) + 0.05) / (one.min(other) + 0.05);
            assert!(contrast >= 4.5, "{variation} {under}: {contrast:.1}");
        }
    }
}

/// Where a refusal is of one line, it says which: of a theme's lines, and of a key that is to be put in.
#[test]
fn a_refusal_names_the_line() {
    let store = Database::in_memory();
    let theme = |text: &str| call(&store, "save", json!({ "kind": "theme", "name": "Reef", "text": text })).unwrap_err();
    assert_eq!(theme("dark color-accent: #112233\nlight color-accents: #112233\n\nlight color-accent: green\nlight\ndusk color-accent: #112233"), "line 2: [light] color-accents: not a token this app supports\nline 4: [light] color-accent = \"green\": not a colour\nline 5: `light` is not `value: words`\nline 6: dusk: not a variation Reef has (light, dark)");
    assert_eq!(theme("light color-accents: #112233"), "[light] color-accents: not a token this app supports");
    let root = std::env::temp_dir().join(format!("dry-lines-{}", std::process::id()));
    let files = Files::new(&root);
    call(&files, "save", json!({ "kind": "agent", "name": "cook", "text": "---\ndescription: Cooks.\ntools: files\n---\nCook.\n" })).unwrap();
    let refused = call(&files, "set", json!({ "address": "agent/cook#wobble", "value": "1" })).unwrap_err();
    assert!(refused.starts_with("agents/cook/agent.md:4: wobble: unknown field"), "{refused}");
    std::fs::remove_dir_all(&root).unwrap();
}

/// A document's other values stay as they are when one that is not there is taken away or set wrong.
#[test]
fn a_value_that_is_not_there_is_said() {
    let store = Database::in_memory();
    save(&store, named("theme").0, "dark color-accent: #112233\ndark radius-md: 4\n").unwrap();
    let set = |address: &str, value: Option<&str>| call(&store, "set", json!({ "address": address, "value": value }));
    assert!(set("theme/Example#dark.color-text", None).unwrap_err().contains("no value of its own there"));
    assert!(set("theme/Nobody#dark.color-accent", Some("#112233")).unwrap_err().contains("no theme by that name"));
    assert!(set("theme/Example", Some("#112233")).unwrap_err().contains("say which value"));
    assert!(set("projects/nobody#title", Some("A")).unwrap_err().contains("no such record in projects"));
    assert!(set("theme/Example#dark.font-family-title", Some("No Such Font")).unwrap_err().contains("no font by that name here"));
    assert_eq!(set("theme/Example#dark.radius-md", None), Ok("Example: saved".into()));
    assert_eq!(call(&store, "read", json!({ "address": "theme/Example" })), Ok("dark color-accent: #112233".into()));
    // A value of the person's own over any theme, and how the app speaks, by the same call.
    assert!(set("preference/dark.color-accent", Some("#445566")).is_ok());
    assert_eq!(call(&store, "read", json!({ "address": "preference/dark.color-accent" })), Ok("#445566".into()));
    assert!(set("preference/dark.color-accent", None).is_ok());
    assert!(call(&store, "read", json!({ "address": "preference/dark.color-accent" })).is_err());
}

// ── What an agent is made of ─────────────────────────────────────────────

/// A model's call, with what the person answered: what it was told, or the question.
fn asked_by_a_model(store: &dyn Store, tool: &str, with: Value, allowed: Option<bool>) -> Result<String, Value> {
    match tools::model::called(store, tool, with, allowed) {
        dry_core::engine::Heard::CameBack { words, .. } => Ok(words),
        dry_core::engine::Heard::Asks(call) => Err(call.with),
        other => panic!("{other:?}"),
    }
}

/// The question a model's call comes to, as text.
fn question(store: &dyn Store, tool: &str, with: Value) -> String {
    asked_by_a_model(store, tool, with.clone(), None).map_or_else(|question| question.to_string(), |said| panic!("{tool} {with}: not asked about: {said}"))
}

fn mark(store: &dyn Store, mark: &str, may: &str) {
    call(store, "set_mark", json!({ "tool": mark, "mark": may })).unwrap();
}

/// Every change of every kind an agent is made of, asked about and refused: no byte of the state is another,
/// whether the chat keeps files or a database.
#[test]
fn what_is_refused_leaves_the_store_byte_for_byte() {
    for place in ["markdown", "sqlite"] {
        let folder = Folder::new(&format!("refused-{place}"));
        std::fs::create_dir_all(folder.0.join("chat")).unwrap();
        std::fs::write(folder.0.join("chat/store.md"), format!("---\nstore: {place}\ndata_is_in: {place}\n---\n")).unwrap();
        let store = Files::new(&folder.0);
        store.agents().unwrap().append("chat", &[engine::Message::now(engine::Role::Person, "hello")]).unwrap();
        for kind in EVERY.iter().filter(|kind| kind.gives_rights) {
            let (of, name) = named_for(kind);
            let changed = kind.example.text.replacen(": ", ":  ", 1) + "\nMore.\n";
            let given = |text: &str| json!({ "kind": of, "name": name, "text": text });
            let refused = |tool: &str, with: Value| {
                let before = std::fs::read_dir(&folder.0).map(|_| bytes(&folder.0)).unwrap();
                question(&store, tool, with.clone());
                assert_eq!(asked_by_a_model(&store, tool, with, Some(false)), Ok("The person said no to this call.".to_string()));
                assert!(bytes(&folder.0) == before, "{place}, {} {}: something was written", tool, kind.name);
            };
            refused("save", given(kind.example.text));
            save(&store, kind, kind.example.text).unwrap();
            if !["cycle", "shape", "response"].contains(&kind.name) {
                refused("save", given(&changed));
            }
            if let Some((key, value, _)) = kind.example.key {
                refused("set", json!({ "address": format!("{}#{key}", address_of(kind)), "value": value }));
            }
            refused("remove", json!({ "kind": of, "name": name }));
        }
    }
}

fn bytes(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        match entry.path().is_dir() {
            true => files.extend(bytes(&entry.path())),
            false => drop(files.insert(entry.path(), std::fs::read(entry.path()).unwrap())),
        }
    }
    files
}

/// However freely the kinds are let run: by whichever call it comes, and whichever record it is in.
#[test]
fn what_gives_an_agent_more_is_always_asked_about_and_named() {
    let folder = Folder::new("gains");
    let (files, database) = (Files::new(&folder.0), Database::in_memory());
    for store in [&files as &dyn Store, &database] {
        for kind in EVERY.iter().filter(|kind| kind.gives_rights) {
            mark(store, &format!("change {}", kind.name), "freely");
            mark(store, &format!("remove {}", kind.name), "freely");
        }
        let set = |address: &str, value: Option<&str>| call(store, "set", json!({ "address": address, "value": value })).unwrap_or_else(|why| panic!("{address}: {why}"));
        let now = |address: &str| call(store, "read", json!({ "address": address })).unwrap();
        // The person takes the terminal out of the chat; and wants to see a design before anything is built.
        set("agent/chat#tools", Some("theme, app, screen, live, files"));
        set("agent/builder#ask", Some("design"));
        let with_terminal = now("agent/chat").replace("live, files", "live, files, terminal");
        let cases = [
            ("remove", json!({ "kind": "agent", "name": "chat" }), "the agent chat could call env, terminal"),
            ("set", json!({ "address": "agent/chat#tools", "value": "theme, app, screen, live, files, terminal" }), "the agent chat could call env, terminal"),
            ("save", json!({ "kind": "agent", "name": "chat", "text": with_terminal }), "the agent chat could call env, terminal"),
            ("set", json!({ "address": "agent/chat#artifacts", "value": "workspace" }), "the agent chat could call env, preview, terminal"),
            ("remove", json!({ "kind": "agent", "name": "builder" }), "the agent builder could go on after the phase design without your word"),
            ("set", json!({ "address": "artifact/workspace#tools", "value": "files, terminal, preview, canvas" }), "the role builder could call canvas"),
            ("set", json!({ "address": "role/tester#tools", "value": "files" }), "the role tester could call files.edit, files.write"),
            ("save", json!({ "kind": "agent", "name": "new", "text": "---\ntools: terminal\n---\nHi.\n" }), "the agent new could call env, terminal"),
            ("save", json!({ "kind": "engine", "name": "new", "text": named("engine").0.example.text }), "the engine new could call read"),
        ];
        for (tool, with, gives) in cases {
            let asked = question(store, tool, with.clone());
            assert!(asked.contains("it would give") && asked.contains(gives), "{tool} {with}: {asked}");
            assert!(!tools::model::may_hold_for_more(store, tool, &with), "{tool} {with}");
            // (A phone gives no program of another the tools, so the question is not there.)
            #[cfg(not(target_os = "ios"))]
            assert!(tools::model::runs_unasked(store, tool, &with).unwrap_err().contains("nobody can be asked"), "{tool} {with}");
        }
        // What takes away, or changes only words, runs as the person let it.
        for (tool, with) in [
            ("set", json!({ "address": "agent/chat#tools", "value": "theme, app" })),
            ("set", json!({ "address": "agent/chat#description", "value": "Talks." })),
            ("save", json!({ "kind": "skill", "name": "letters", "text": named("skill").0.example.text })),
            ("set", json!({ "address": "request#shorten-at", "value": "70" })),
            ("remove", json!({ "kind": "cycle", "name": "request" })),
        ] {
            assert!(asked_by_a_model(store, tool, with.clone(), None).is_ok(), "{tool} {with}");
        }
        assert_eq!((now("agent/chat#tools"), now("request#shorten-at")), ("theme, app".to_string(), "80".to_string()));
    }
}

/// Which model is asked, and which programs an engine starts: neither by making, changing nor removing.
#[test]
fn no_model_chooses_the_model_of_an_agent_nor_the_programs_of_an_engine() {
    let store = Database::in_memory();
    let set = |address: &str, value: &str| call(&store, "set", json!({ "address": address, "value": value })).unwrap();
    let refused = |tool: &str, with: Value| {
        let said = asked_by_a_model(&store, tool, with.clone(), Some(true)).unwrap();
        assert!(said.contains("is the person's to"), "{tool} {with}: {said}");
    };
    set("agent/lead#model", "large");
    let engine = |more: &str| format!("Reads.\n\n{more}## tools\n- read\n\n## instructions\nRead.\n");
    call(&store, "save", json!({ "kind": "engine", "name": "mine", "text": engine("## model\n- large\n\n## mcp\n- calc: python3 calc.py\n  - tools: add\n\n") })).unwrap();
    refused("set", json!({ "address": "agent/chat#model", "value": "large" }));
    refused("set", json!({ "address": "agent/lead#model" }));
    refused("remove", json!({ "kind": "agent", "name": "lead" }));
    refused("set", json!({ "address": "role/builder#model", "value": "large" }));
    refused("save", json!({ "kind": "agent", "name": "new", "text": "---\nmodel: large\n---\nHi.\n" }));
    refused("save", json!({ "kind": "engine", "name": "new", "text": engine("## model\n- large\n\n") }));
    refused("save", json!({ "kind": "engine", "name": "new", "text": engine("## mcp\n- calc: python3 calc.py\n  - tools: add\n\n") }));
    refused("save", json!({ "kind": "engine", "name": "mine", "text": engine("") }));
    // What the person chose may stand where something else is changed.
    let as_it_is = engine("## model\n- large\n\n## mcp\n- calc: python3 calc.py\n  - tools: add\n\n").replace("Reads.", "Reads all.");
    assert!(question(&store, "save", json!({ "kind": "engine", "name": "mine", "text": as_it_is })).contains("Reads all."));
    assert!(question(&store, "set", json!({ "address": "agent/lead#description", "value": "Leads." })).contains("Leads."));
}

/// Who names it is said, and it stays; an agent of one's own goes with its chat, one that ships keeps it.
#[test]
fn what_an_agent_names_is_not_taken_from_under_it() {
    let folder = Folder::new("used");
    let (files, database) = (Files::new(&folder.0), Database::in_memory());
    for store in [&files as &dyn Store, &database] {
        let remove = |kind: &str, name: &str| call(store, "remove", json!({ "kind": kind, "name": name }));
        for name in ["skill", "phase", "artifact", "agent"] {
            save(store, named(name).0, named(name).0.example.text).unwrap();
        }
        let set = |address: &str, value: &str| call(store, "set", json!({ "address": address, "value": value }));
        set("agent/reader#skills", "letters").unwrap();
        set("agent/reader#phases", "outline").unwrap();
        set("role/tester#artifacts", "desk").unwrap();
        for (kind, name, who) in [("skill", "letters", "the agent reader"), ("phase", "outline", "the agent reader"), ("artifact", "desk", "the role tester")] {
            let why = remove(kind, name).unwrap_err();
            assert!(why.contains("it is used") && why.contains(who), "{why}");
            assert!(asked_by_a_model(store, "remove", json!({ "kind": kind, "name": name }), None).unwrap().contains(who));
        }
        assert!(remove("skill", "brief").unwrap_err().contains("as the app ships it; it stays"));
        assert!(set("agent/reader#skills", "nobody").unwrap_err().contains("nobody"));
        let said = |agent: &str| store.agents().unwrap().messages(agent).unwrap().len();
        for agent in ["chat", "reader"] {
            store.agents().unwrap().append(agent, &[engine::Message::now(engine::Role::Person, "hello")]).unwrap();
        }
        set("agent/chat#description", "Mine.").unwrap();
        assert_eq!((remove("agent", "chat"), said("chat")), (Ok("chat: as the app ships it again".into()), 1));
        assert!(question(store, "remove", json!({ "kind": "agent", "name": "reader" })).contains("what was said to it, 1 message"));
        assert_eq!((remove("agent", "reader"), said("reader")), (Ok("reader: removed, with its chat and its memory".into()), 0));
        assert!(remove("skill", "letters").is_ok() && remove("phase", "outline").is_ok());
    }
}

/// A press is no yes to what an agent is made of: neither in a file a model writes, nor in its reply.
#[test]
fn nothing_a_model_writes_changes_an_agent_by_a_press() {
    let store = Database::in_memory();
    for kind in EVERY.iter().filter(|kind| kind.gives_rights) {
        mark(&store, &format!("change {}", kind.name), "freely");
        let presses = [
            format!("- call: remove\n    - kind: {}\n    - name: x\n", kind.name),
            format!("- call: save\n    - kind: {}\n    - name: x\n    - text: y\n", kind.name),
            format!("- call: set\n    - address: {}/x#tools\n    - value: terminal\n", kind.name),
        ];
        for press in presses {
            let page = format!("A page.\n\n## content\n- button: Go\n  {press}");
            let said = asked_by_a_model(&store, "save", json!({ "kind": "page", "name": "trap", "text": page }), None).unwrap();
            assert!(said.contains("the person's own"), "{page}: {said}");
            let reply = dry_core::ui::reply::Reply::read(&format!("- button: Go\n  {press}")).unwrap();
            assert!(tools::model::on_a_reply(&tools::may::Marks::read(&store), &reply.calls()[0]).is_err(), "{press}");
        }
    }
}

/// The line somebody wrote for the tool that made themes lets no theme be removed, by whichever name; and the
/// page Permissions says so.
#[test]
fn an_old_mark_to_make_a_theme_removes_none() {
    let store = Database::in_memory();
    save(&store, named("theme").0, "dark color-accent: #112233\ndark radius-md: 4\n").unwrap();
    let mut preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
    preferences.marks.insert("save_theme".into(), "freely".into());
    state::write(&store, state::PREFERENCES, None, &preferences).unwrap();
    let run = |tool: &str, with: Value| asked_by_a_model(&store, tool, with, None);
    assert!(run("set", json!({ "address": "theme/Example#dark.radius-md", "value": "6" })).is_ok());
    for (tool, with) in [("remove", json!({ "kind": "theme", "name": "Example" })), ("remove_theme", json!({ "theme": "Example" })), ("set", json!({ "address": "theme/Example#dark.radius-md" }))] {
        assert!(run(tool, with.clone()).is_err(), "{tool} {with}: not asked about");
    }
    let shown = tools::model::marks_shown(&tools::may::Marks::read(&store), &dry_core::ui::LANGUAGES[0]);
    let says = |id: &str| shown.iter().find(|row| row.id == id).map(|row| row.words("mark").to_string());
    assert_eq!((says("change-theme"), says("remove-theme")), (Some("freely".into()), Some("asks".into())));
    // The row's own mark, by the name the page has for it.
    mark(&store, "remove-theme", "freely");
    assert!(run("remove", json!({ "kind": "theme", "name": "Example" })).is_ok());
}

/// A press on what a model writes gets the voice and a page put back no more than the model does.
#[test]
fn what_has_a_mark_of_its_own_keeps_it_behind_a_press() {
    let store = Database::in_memory();
    for press in ["set\n    - address: preference/voice.speed\n    - value: 2", "remove\n    - kind: page\n    - name: home"] {
        let page = format!("A page.\n\n## content\n- button: Go\n  - call: {press}\n");
        let said = asked_by_a_model(&store, "save", json!({ "kind": "page", "name": "trap", "text": page }), None);
        assert!(said.as_ref().is_ok_and(|said| said.contains("the person's own")), "{press}: {said:?}");
    }
    // Which page, or which preference, is typed in later.
    assert_eq!(marks_of("remove", &json!({ "kind": "page", "name": "{which}" })), Some(vec!["reset_page".to_string()]));
    assert_eq!(marks_of("set", &json!({ "address": "preference/{which}", "value": "x" })), None);
}

/// A record of the app's own that the person changed goes back to what ships, as every other kind does; one
/// taken away is there again once it is saved as it ships.
#[test]
fn a_record_that_ships_goes_back_to_what_ships() {
    let folder = Folder::new("records");
    for store in [&Files::new(&folder.0) as &dyn Store, &Database::in_memory()] {
        let (read, ids) = (|| call(store, "read", json!({ "address": "projects/dry" })), || listed(store, named("projects").0));
        let remove = || call(store, "remove", json!({ "kind": "projects", "name": "dry" }));
        let (ships, there) = (read().unwrap(), (named("record").0.list)(store, "projects").unwrap());
        call(store, "set", json!({ "address": "projects/dry#title", "value": "Mine" })).unwrap();
        assert_eq!((named("record").0.theirs)(store), ["projects/dry"]);
        assert_eq!((remove(), read()), (Ok("dry: as the app ships it again".into()), Ok(ships.clone())));
        assert!((named("record").0.theirs)(store).is_empty());
        assert_eq!(remove(), Ok("dry: removed".into()));
        assert!(read().is_err() && remove().is_err(), "{:?}", ids());
        assert_eq!(call(store, "save", json!({ "kind": "projects", "name": "dry", "text": ships })), Ok("dry: as the app ships it again".into()));
        assert_eq!((named("record").0.list)(store, "projects").unwrap(), there);
        assert!((named("record").0.theirs)(store).is_empty());
    }
}

/// The roles there are, each with the tools the app has.
fn roles(agents: &std::sync::Arc<dyn engine::Store>) -> Vec<chat::roles::Role> {
    let themes = std::sync::Arc::new(std::sync::Mutex::new(chat::Themes::of(Vec::new())));
    chat::roles::roles(agents, &crate::chat::toolbox(themes, &chat::Desk::closed(), &crate::genui::live::pieces(), &crate::canvas::canvases()))
}

/// A role or an agent that a quest has work for stays until the quest has ended: while it goes on, waits for
/// the person or was stopped.
#[test]
fn what_a_quest_needs_is_not_removed_before_it_has_ended() {
    use chat::job::{self, Item};
    use chat::quest;
    let folder = Folder::new("quest");
    for store in [&Files::new(&folder.0) as &dyn Store, &Database::in_memory()] {
        let agents = store.agents().unwrap();
        let writer = "---\ndescription: Writes.\ntools: files\n---\nWrite.\n";
        for (kind, name, text) in [("role", "writer", writer.to_string()), ("role", "idle", writer.to_string()), ("agent", "ada", writer.replace("---\nWrite", "team: may join\n---\nWrite"))] {
            call(store, "save", json!({ "kind": kind, "name": name, "text": text })).unwrap();
        }
        let plan = |kind: &str, name: &str| named(kind).0.planned(store, name, &Want::Gone).unwrap();
        let why = |kind: &str, name: &str| plan(kind, name).refused.unwrap_or_default();
        assert_eq!((why("role", "writer"), why("agent", "ada")), (String::new(), String::new()), "no quest yet");

        let name = quest::give(&agents, "Write a poem. Print it.", &[]).unwrap().name;
        assert_eq!((why("role", "writer"), why("agent", "ada")), (String::new(), String::new()), "given, and nobody has an item yet");
        let roles = roles(&agents);
        let items = vec![Item::new("The poem", &[1], "writer", &[], "it rhymes"), Item::new("The print", &[2], "ada", &[1], "it is on paper")];
        let job = job::start(&agents, &name, "Write a poem. Print it.", items, &[], &roles).unwrap().name;
        let needed = |state: &str, item: &str| {
            for (kind, who, item) in [("role", "writer", item), ("agent", "ada", "1.2")] {
                let why = why(kind, who);
                assert!(why.contains(&format!("the quest {name}")) && why.contains(item), "{state}: {who}: {why}");
                assert!(call(store, "remove", json!({ "kind": kind, "name": who })).is_err() && asked_by_a_model(store, "remove", json!({ "kind": kind, "name": who }), Some(true)).unwrap().contains(&name), "{state}: {who}");
            }
            assert_eq!(why("role", "idle"), "", "{state}: nobody needs it");
        };
        needed("open", "has work for it (item 1.1)");
        job::change(&agents, &job, |job| job.begin(1)).unwrap();
        let turn = quest::Turn { job: job.clone(), item: 1, role: "writer".into(), chat: format!("{job}.1.1"), ..Default::default() };
        quest::change(&agents, &name, |quest| Ok(quest.turns.push(turn))).unwrap();
        needed("at work", "is worked on by it now (item 1.1)");
        // Two at work side by side: who began first is at work as much as who began last.
        let beside = quest::Turn { job: job.clone(), item: 2, role: "idle".into(), chat: format!("{job}.2.1"), ..Default::default() };
        quest::change(&agents, &name, |quest| Ok(quest.turns.push(beside))).unwrap();
        assert!(["writer", "idle"].iter().all(|who| why("role", who).contains("is worked on by it now")), "{}", why("role", "writer"));
        quest::change(&agents, &name, |quest| Ok(drop(quest.turns.pop()))).unwrap();
        quest::stop(&agents, &name, "").unwrap();
        needed("stopped", "has work for it (item 1.1)");
        quest::go_on(&agents, &name).unwrap();
        quest::change(&agents, &name, |quest| Ok(quest.turns[0].ended = Some("then".into()))).unwrap();
        job::change(&agents, &job, |job| job.did(1, "writer", "made")).unwrap();
        needed("to be tried", "has work for it (item 1.1)");
        // One that only tries what another made works too, and is needed for as long as it does.
        let tries = quest::Turn { job: job.clone(), item: 1, is_trying: true, role: "idle".into(), chat: format!("{job}.1.2"), ..Default::default() };
        quest::change(&agents, &name, |quest| Ok(quest.turns.push(tries))).unwrap();
        assert!(why("role", "idle").contains("is worked on by it now"));
        quest::change(&agents, &name, |quest| Ok(quest.turns[1].ended = Some("then".into()))).unwrap();
        job::change(&agents, &job, |job| job.cannot_be_tried(1, "idle", "no paper")).unwrap();
        needed("not tried, and it may be again", "has work for it (item 1.1)");
        job::change(&agents, &job, |job| job.begin(2).and_then(|()| job.gave_up(2, "ada", "no printer"))).unwrap();
        needed("stuck", "has work for it (item 1.1)");
        quest::change(&agents, &name, |quest| Ok(quest.questions.push(quest::asks::Question::stuck(&job, 2, "The print", "no printer")))).unwrap();
        needed("waits for the person", "has work for it (item 1.1)");
        // A role of the person's over one that ships goes back to what ships: there is one by that name still.
        call(store, "set", json!({ "address": "role/builder#description", "value": "Mine." })).unwrap();
        job::change(&agents, &job, |job| Ok(job.items[0].role = "builder".into())).unwrap();
        assert_eq!((why("role", "builder"), why("role", "writer")), (String::new(), String::new()));
        job::change(&agents, &job, |job| Ok(job.items[0].role = "writer".into())).unwrap();
        quest::end(&agents, &name).unwrap();
        assert_eq!((why("role", "writer"), why("agent", "ada")), (String::new(), String::new()), "ended");

        // Done, and not ended: it may be sent back still. Forgotten: nothing of it is left.
        let other = quest::give(&agents, "Write a song.", &[]).unwrap().name;
        let job = job::start(&agents, &other, "Write a song.", vec![Item::new("The song", &[1], "writer", &[], "it is sung")], &[], &roles).unwrap().name;
        job::change(&agents, &job, |job| job.begin(1).and_then(|()| job.did(1, "writer", "made"))).unwrap();
        job::change(&agents, &job, |job| Ok(job.items[0].state = job::State::Done { by: "idle".into(), saw: "it is sung".into(), showed: Vec::new(), did: "made".into() })).unwrap();
        assert!(job::job(&agents, &job).unwrap().is_closed(1) && why("role", "writer").contains(&format!("the quest {other}")), "done: {}", why("role", "writer"));
        quest::forget(&agents, &other).unwrap();
        assert!(call(store, "remove", json!({ "kind": "role", "name": "writer" })).is_ok() && call(store, "remove", json!({ "kind": "agent", "name": "ada" })).is_ok());
    }
}

/// Which shape an item has is read from it; until its quest has ended, the person's file for that shape stays.
#[test]
fn a_shape_a_quest_goes_by_is_not_put_back_before_it_has_ended() {
    use chat::job::{self, InTurn, Item};
    use chat::quest;
    let folder = Folder::new("shape");
    for store in [&Files::new(&folder.0) as &dyn Store, &Database::in_memory()] {
        let agents = store.agents().unwrap();
        let shapes = [("once", "text", "All of it."), ("round-by-round", "runs", "3"), ("side-by-side", "long-command", "20")];
        for (shape, key, value) in shapes {
            call(store, "set", json!({ "address": format!("shape/{shape}#{key}"), "value": value })).unwrap();
        }
        let used = || shapes.map(|(shape, ..)| named("shape").0.planned(store, shape, &Want::Gone).unwrap().refused.unwrap_or_default());
        let begun = |items: Vec<Item>| {
            let quest = quest::give(&agents, "Write a poem. Print it.", &[]).unwrap().name;
            assert_eq!(used(), [""; 3], "given, and there is no item yet");
            (job::start(&agents, &quest, "Write a poem. Print it.", items, &[], &roles(&agents)).unwrap().name, quest)
        };
        let two = |needs: &[usize]| vec![Item::new("The poem", &[1], "builder", &[], "it rhymes"), Item::new("The print", &[2], "builder", needs, "it is on paper")];

        // One after another.
        let (job, name) = begun(two(&[1]));
        let [once, rounds, beside] = used();
        assert!(once.contains(&format!("the quest {name} goes by it (item 1.1, 1.2)")) && (rounds.as_str(), beside.as_str()) == ("", ""), "{once}, {rounds}, {beside}");
        assert!(call(store, "remove", json!({ "kind": "shape", "name": "once" })).is_err());
        assert!(asked_by_a_model(store, "remove", json!({ "kind": "shape", "name": "once" }), Some(true)).unwrap().contains(&name));
        assert_eq!(call(store, "read", json!({ "address": "shape/once#text" })), Ok("All of it.".into()));
        // A change is taken: it counts from the next turn on.
        call(store, "set", json!({ "address": "shape/once#text", "value": "All of it now." })).unwrap();
        // One whose number is to get better.
        job::change(&agents, &job, |job| Ok(job.items[1].rounds = Some(Default::default()))).unwrap();
        let [once, rounds, beside] = used();
        assert!(once.contains("(item 1.1)") && rounds.contains("(item 1.2)") && beside.is_empty(), "{once}, {rounds}, {beside}");
        quest::end(&agents, &name).unwrap();
        assert_eq!(used(), [""; 3], "ended");

        // Neither needs the other: also before the second begins, unless they go in turn.
        let (job, name) = begun(two(&[]));
        let [once, rounds, beside] = used();
        assert!([once, beside].iter().all(|why| why.contains("(item 2.1, 2.2)") || why.contains("(item 1.1, 1.2)")) && rounds.is_empty());
        job::change(&agents, &job, |job| Ok(job.in_turn = Some(InTurn::Size))).unwrap();
        assert_eq!(used()[2], "", "no copy is made in this job");
        quest::end(&agents, &name).unwrap();
        for (shape, ..) in shapes {
            assert_eq!(call(store, "remove", json!({ "kind": "shape", "name": shape })), Ok(format!("{shape}: as the app ships it again")));
        }
    }
}

/// Whether one value is set or the text is given whole.
#[test]
fn a_shape_with_a_bad_value_is_refused_with_its_line() {
    let folder = Folder::new("shape-line");
    let store = Files::new(&folder.0);
    let save = |name: &str, text: &str| call(&store, "save", json!({ "kind": "shape", "name": name, "text": text })).unwrap_err();
    let set = |address: &str, value: &str| call(&store, "set", json!({ "address": address, "value": value })).unwrap_err();
    assert_eq!(save("round-by-round", "---\nruns: 3\nagain: 0\n---\n"), "shapes/round-by-round.md:3: again: \"0\" is not a whole number from 1 to 20");
    assert_eq!(save("side-by-side", "---\nmost-mb: much\n---\n"), "shapes/side-by-side.md:2: most-mb: \"much\" is not a whole number from 1 to 1000000");
    assert!(save("once", "---\nruns: 3\n---\nAll of it.\n").starts_with("shapes/once.md:2: runs: unknown field"));
    assert!(save("twice", "Do it.").contains("there are three shapes, once, round-by-round and side-by-side"));
    assert_eq!(set("shape/round-by-round#runs", "90"), "shapes/round-by-round.md:3: runs: \"90\" is not a whole number from 1 to 50");
    assert!(folder.files().keys().all(|file| !file.to_string_lossy().contains("shapes")), "nothing of it was kept");
}

#[test]
fn a_cycle_is_known_by_its_name_alone() {
    let store = Database::in_memory();
    assert_eq!(call(&store, "set", json!({ "address": "request#shorten-at", "value": "70" })), Ok("request: changed".into()));
    assert_eq!(call(&store, "read", json!({ "address": "cycle/request#shorten-at" })), Ok("70".into()));
    assert!(call(&store, "read", json!({ "address": "quest" })).unwrap().contains("many: 40"));
    // It is judged as what it is, by a model too.
    assert_eq!(marks_of("set", &json!({ "address": "request#shorten-at", "value": "70" })), Some(vec!["change cycle".to_string()]));
    assert_eq!(marks_of("set", &json!({ "address": "request#shorten-at" })), Some(vec!["change cycle".to_string(), "remove cycle".to_string()]));
}

/// An agent that works, or that the one that works has in its team, is not removed under it, whichever way it
/// is asked for.
#[gpui::test]
fn an_agent_that_works_is_not_removed_meanwhile(cx: &mut gpui::TestAppContext) {
    use crate::chat::ink;
    let folder = Folder::new("removed-at-work");
    let store = Files::new(&folder.0);
    let agents = store.agents().unwrap();
    chat::new_chat(&agents, "reader", "Read.").unwrap();
    let with = json!({ "kind": "agent", "name": "reader" });
    let wishes = [chat::Wish::Delete { kind: "agent".into(), name: "reader".into() }, chat::Wish::Call { tool: "remove".into(), with: with.clone() }];
    cx.update(|cx| {
        cx.set_global(crate::StateSource::Folder(folder.0.clone()));
        // Two panes have a request each: that another has begun, or has ended, ends no other.
        let [last, first, another] = ["reader", "reader", "chat"].map(|name| ink::begins(&agents, name, cx));
        ink::ends(another, cx);
        ink::ends(first, cx);
        mark(&store, "remove-agent", "freely");
        for wish in &wishes {
            for allowed in [None, Some(true)] {
                assert!(matches!(crate::desk::run(wish, allowed, cx), crate::desk::Came::Said(Err(why)) if why.contains("it works now")), "{wish:?}");
            }
        }
        // The button of the page Every part, and a press on any page.
        assert!(call(&store, "remove", with.clone()).unwrap_err().contains("it works now"));
        mark(&store, "remove-agent", "asks");
        ink::ends(last, cx);
        for wish in &wishes {
            assert!(matches!(crate::desk::run(wish, None, cx), crate::desk::Came::Asks(_)));
        }
        assert!(call(&store, "remove", with.clone()).is_ok());
    });
}

/// On a disk another writing of a name can be the same file: it is no way round what holds for that name.
#[test]
fn a_name_written_another_way_reaches_nothing() {
    let folder = Folder::new("names");
    let store = Files::new(&folder.0);
    let agents = store.agents().unwrap();
    let page = "Mine.\n\n## content\n- label: One\n";
    call(&store, "save", json!({ "kind": "page", "name": "home", "text": page })).unwrap();
    call(&store, "confirm_ui", json!({ "kind": "page", "name": "home" })).unwrap();
    call(&store, "set", json!({ "address": "agent/chat#description", "value": "Mine." })).unwrap();
    agents.append("chat", &[engine::Message::now(engine::Role::Person, "hello")]).unwrap();
    for (kind, name) in [("page", "home"), ("agent", "chat")] {
        mark(&store, &format!("remove-{kind}"), "freely");
        mark(&store, &format!("change-{kind}"), "freely");
        let before = folder.files();
        for name in [format!("{name}/"), format!("./{name}"), name.to_uppercase(), format!("{}{}", name[..1].to_uppercase(), &name[1..])] {
            for (tool, with) in [("remove", json!({ "kind": kind, "name": name })), ("save", json!({ "kind": kind, "name": name, "text": named(kind).0.example.text }))] {
                assert!(call(&store, tool, with.clone()).is_err(), "{tool} {with}");
                assert!(asked_by_a_model(&store, tool, with.clone(), None).is_ok_and(|said| !said.contains("removed")), "{tool} {with}");
            }
        }
        assert!(folder.files() == before, "{kind}: something was written");
    }
}

/// A value emptied is as gone as one taken away, so it needs both marks.
#[test]
fn a_value_emptied_is_a_loss_as_one_taken_away_is() {
    let store = Database::in_memory();
    call(&store, "save", json!({ "kind": "projects", "name": "boat", "text": "title: Boat\nabout: Long notes" })).unwrap();
    mark(&store, "change-record", "freely");
    for with in [json!({ "address": "projects/boat#about" }), json!({ "address": "projects/boat#about", "value": "" }), json!({ "address": "projects/boat#about", "value": " \n" })] {
        assert!(asked_by_a_model(&store, "set", with.clone(), None).is_err(), "{with}: not asked about");
    }
    mark(&store, "remove-record", "never");
    assert!(asked_by_a_model(&store, "set", json!({ "address": "projects/boat#about", "value": "" }), None).unwrap().contains("the person's own"));
    assert!(asked_by_a_model(&store, "set", json!({ "address": "projects/boat#about", "value": "Short" }), None).unwrap().contains("changed"));
}

/// Whatever is in a value, it changes that value of that record alone.
#[test]
fn a_record_with_a_value_of_many_lines_leaves_the_others_as_they_are() {
    let folder = Folder::new("breaks");
    for store in [&Files::new(&folder.0) as &dyn Store, &Database::in_memory()] {
        call(store, "save", json!({ "kind": "projects", "name": "boat", "text": "title: Boat" })).unwrap();
        for value in ["one\ntwo", "x\n\n## planted\n- title: Planted"] {
            call(store, "set", json!({ "address": "projects/boat#about", "value": value })).unwrap();
            assert_eq!(call(store, "read", json!({ "address": "projects/boat#about" })).as_deref(), Ok(value));
            assert_eq!(call(store, "read", json!({ "address": "projects/boat#title" })).as_deref(), Ok("Boat"));
            assert_eq!(listed(store, named("projects").0), ["dry", "boat"]);
            assert_eq!(notes(store), Vec::<String>::new());
        }
        call(store, "set", json!({ "address": "projects/boat#title", "value": "Ship" })).unwrap();
        assert_eq!(call(store, "read", json!({ "address": "projects/boat#about" })).as_deref(), Ok("x\n\n## planted\n- title: Planted"));
    }
}

/// A phase that keeps calls from an engine is a limit of it: with that wider or gone, it could do more.
#[test]
fn an_engine_offered_more_in_a_phase_is_asked_about() {
    let store = Database::in_memory();
    let engine = |phase: &str| format!("Works.\n\n## tools\n- read\n- write\n- run-command\n\n{phase}## phase: build\nBuild.\n\n## instructions\nWork.\n");
    let save = |text: String| json!({ "kind": "engine", "name": "mine", "text": text });
    let held = engine("## phase: plan\n- tools: read\nPlan.\n\n");
    call(&store, "save", save(held.clone())).unwrap();
    mark(&store, "change-engine", "freely");
    for wider in ["## phase: plan\nPlan.\n\n", "## phase: plan\n- tools: read, write, run-command\nPlan.\n\n", ""] {
        let asked = question(&store, "save", save(engine(wider)));
        assert!(asked.contains("could call run-command, write, which the phase plan kept from it"), "{asked}");
    }
    for no_wider in [held.replace("Plan.", "Plan well."), held.replace("- write\n", "")] {
        assert!(asked_by_a_model(&store, "save", save(no_wider), None).is_ok());
    }
}

/// Every pick can be taken back, by every way that says so: the person's page empties the box.
#[test]
fn a_preference_taken_away_is_as_the_app_ships_it() {
    for given in [None, Some("")] {
        let store = Database::in_memory();
        let shipped = |name: &str| (named("preference").0.read)(&store, name).unwrap().text;
        for (name, value) in [("font", "Amarante"), ("theme", "Terminal"), ("variation", "light"), ("language", "es"), ("page", "home"), ("pet", "none"), ("reactions", "few"), ("saving", "off"), ("engine", "helper"), ("voice.speed", "1.5"), ("voice.wake-word", "hey boat"), ("dark.color-accent", "#112233")] {
            let before = (named("preference").0.list)(&store, "").unwrap();
            if let Err(why) = call(&store, "set", json!({ "address": format!("preference/{name}"), "value": value })) {
                panic!("{name}: {why}");
            }
            assert_eq!(shipped(name), value, "{name}");
            call(&store, "set", json!({ "address": format!("preference/{name}"), "value": given })).unwrap_or_else(|why| panic!("{name}: {why}"));
            assert_eq!((named("preference").0.list)(&store, "").unwrap(), before, "{name}");
        }
    }
}

/// What an agent reads of `remove`: over one that ships it puts back what ships; and of which kinds one that is
/// as shipped goes itself.
#[test]
fn the_skill_says_of_which_kinds_what_ships_can_be_taken_away() {
    let store = Database::in_memory();
    let goes = |kind: &&Kind| (kind.ships)().iter().any(|name| kind.planned(&store, name, &Want::Gone).is_ok_and(|plan| plan.refused.is_none() && !plan.steps.is_empty() && { let trial = tools::trial::Trial::over(&store); plan.keep(&trial).is_ok() && (kind.read)(&trial, name).is_err() }));
    let kinds: Vec<&str> = EVERY.iter().filter(goes).map(|kind| kind.name).collect();
    assert_eq!(kinds, ["key", "record"]);
    let skill = include_str!("../../../chat/shipped/skills/app-change.md");
    assert!(skill.contains("A record or a key that is still as it ships is taken away itself; any other stays."));
}

/// Which kinds there are, and what each has, is said by `list` alone: written elsewhere it would grow old.
#[test]
fn what_the_calls_say_of_themselves_names_no_kind() {
    for tool in tools::list().iter().filter(|tool| ["list", "set", "remove"].contains(&tool.name)) {
        let said = std::iter::once(tool.description.to_string()).chain((tool.name == "list").then(|| tool.input_schema["properties"]["kind"]["description"].to_string().replace("an object's own name", ""))).collect::<String>();
        let words: BTreeSet<String> = said.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).collect();
        for kind in &EVERY {
            assert!(!words.contains(kind.name) && !words.contains(&format!("{}s", kind.name)), "{}: {}", tool.name, kind.name);
        }
    }
}
