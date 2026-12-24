//! The page Every part over every kind there is, by the example in each one's declaration.

use dry_core::ui::{LANGUAGES, Ui};

use super::*;
use crate::instances::kept::Kept;
use crate::store::Database;
use crate::tools::may::May;

fn call(store: &dyn Store, tool: &str, with: Value) -> Result<String, String> {
    tools::call(store, tool, with)
}

fn open(store: &dyn Store, kind: &str, name: &str) -> Shown {
    call(store, "open_part", json!({ "kind": kind, "name": name })).unwrap();
    shown(store)
}

/// The page as it is read, with what the app reads it by.
fn shown(store: &dyn Store) -> Shown {
    Shown::of(store, &Opened::read(store), &LANGUAGES[0])
}

/// What a form or a value of the page saves, as a press on it does.
fn saves(store: &dyn Store, place: &str, id: &str, given: &[(&str, &str)]) -> Result<String, String> {
    let values = given.iter().map(|(name, words)| (name.to_string(), words.to_string())).collect();
    crate::live::save(store, &Kept::new(store), Ui::shipped().place(place).unwrap(), Some(id), Some(&values))
}

fn of<'a>(open: &'a [(String, String)], name: &str) -> &'a str {
    open.iter().find(|(known, _)| known == name).map_or("", |(_, words)| words)
}

/// The kind, and the name of its example, as the page opens them: a record by its object.
fn example(kind: &Kind) -> (String, String) {
    kind.example.name.split_once('/').map_or((kind.name.to_string(), kind.example.name.to_string()), |(object, id)| (object.to_string(), id.to_string()))
}

fn line<'a>(shown: &'a Shown, name: &str) -> Option<&'a Record> {
    shown.lines.iter().find(|line| *line.words("name") == *name)
}

#[test]
fn every_kind_is_on_the_page_and_its_example_is_made_changed_and_taken_away_there() {
    let store = Database::in_memory();
    let kinds: Vec<String> = open(&store, "", "").lines.iter().map(|line| line.words("kind").to_string()).collect();
    assert_eq!(kinds, kinds::EVERY.iter().map(|kind| kind.name).collect::<Vec<_>>());
    for kind in kinds::EVERY.iter().filter(|kind| kind.calls.contains(&Does::Save)) {
        let about = |what: &str| format!("{}: {what}", kind.name);
        let (of_kind, name) = example(kind);
        // (Of a kind with one thing alone, it goes by the name it is listed under.)
        let listed = open(&store, &of_kind, "");
        let name = if name.is_empty() { listed.lines[0].words("name").to_string() } else { name };
        let is_there = line(&listed, &name).map(|line| line.words("state").to_string());
        assert_eq!(listed.text.len(), usize::from(is_there.is_none()), "{}", about("a form for a new one"));
        if is_there.is_some() {
            open(&store, &of_kind, &name);
        }
        let before = shown(&store);
        let refused = saves(&store, "part-text", "x", &[("name", &name), ("text", kind.example.wrong)]);
        assert!(refused.is_err(), "{}", about("with a mistake"));
        assert_eq!(shown(&store), before, "{}", about("a mistake changed something"));
        saves(&store, "part-text", "x", &[("name", &name), ("text", kind.example.text)]).unwrap_or_else(|why| panic!("{}: {why}", kind.name));

        // It is open now, with its text, under its own name.
        let one = shown(&store);
        assert_eq!((of(&one.open, "name"), &*one.text[0].words("name")), (&*name, &*name), "{}", about("not opened"));
        assert_eq!(one.text[0].words("text").trim(), kind.example.text.trim(), "{}", about("its text"));
        assert_eq!(!one.values.is_empty(), kind.calls.contains(&Does::Set), "{}", about("its values"));
        if let Some((key, value, wrong)) = kind.example.key {
            saves(&store, "part-values", key, &[("value", value)]).unwrap_or_else(|why| panic!("{}: {why}", kind.name));
            let now = shown(&store).values.into_iter().find(|one| one.id == key).unwrap();
            assert_eq!(&*now.words("value"), value, "{}", about("a value set"));
            assert!(wrong.is_empty() || saves(&store, "part-values", key, &[("value", wrong)]).is_err(), "{}", about("a value it cannot have"));
        }
        let whose = if is_there.is_some() { "changed" } else { "yours" };
        assert_eq!(&*line(&open(&store, &of_kind, ""), &name).unwrap().words("state"), whose, "{}", about("whose it is"));

        // And away again, by the button that stands there.
        let one = open(&store, &of_kind, &name);
        let press = [of(&one.open, "remove"), of(&one.open, "take-away")].concat();
        assert_eq!(press, if is_there.is_some() { "Put back" } else { "Delete" }, "{}", about("what taking it away is called"));
        let done = call(&store, "remove", json!({ "kind": of(&one.open, "kind"), "name": of(&one.open, "name") })).unwrap();
        // The question before it names the thing, and does not say that it is done.
        let asked = [of(&one.open, "remove-about"), of(&one.open, "remove-then")].join("\n");
        assert!(of(&one.open, "remove").is_empty() || asked.contains(&name) && !asked.contains(&done), "{}: {asked}", about("what is asked before"));
        if !of(&one.open, "take-away").is_empty() {
            assert_eq!(of(&shown(&store).open, "waits"), "It is to be taken away");
            call(&store, "confirm_ui", json!({ "kind": of_kind, "name": name })).unwrap();
        }
        assert_eq!(line(&open(&store, &of_kind, ""), &name).map(|line| line.words("state").to_string()), is_there, "{}", about("is as it was"));
    }
}

/// The page is for every kind, so no code of it may say one's name.
#[test]
fn no_kind_is_named_in_the_code_of_the_page() {
    let files = [include_str!("../parts.rs"), include_str!("../tools/parts.rs"), include_str!("../../../../ui/pages/settings/every-part.md")];
    for kind in &kinds::EVERY {
        for file in files {
            let written = file.lines().filter(|line| !line.trim().starts_with("//")).any(|line| line.contains(&format!("\"{}\"", kind.name)));
            assert!(!written, "{}", kind.name);
        }
    }
}

/// A kind that is declared and has no words of its own yet is shown by its declaration.
#[test]
fn a_new_kind_is_called_as_it_is_declared_until_it_has_words() {
    let kite = Kind {
        name: "kite",
        about: "what flies",
        kept: "",
        calls: &[],
        see: May::Open,
        change: May::Asks,
        is_pressed: false,
        ships: Vec::new,
        theirs: |_| Vec::new(),
        list: |_, _| Ok(Vec::new()),
        read: |_, _| Err(String::new()),
        plan: |_, _, _| Err(String::new()),
        used_by: |_, _| Vec::new(),
        is_over: false,
        gives_rights: false,
        set_by: None,
        example: kinds::Example { name: "", text: "", key: None, wrong: "" },
    };
    for language in LANGUAGES {
        assert_eq!((kite.title(language), kite.said(language)), ("kite", "what flies"));
        let theme = kinds::named("theme").0;
        assert!(theme.title(language) != theme.name && theme.said(language) != theme.about);
        // And no words are left of one that is no more.
        for (key, _) in language.every() {
            let Some(name) = key.strip_prefix("kinds.") else { continue };
            assert!(kinds::EVERY.iter().any(|kind| kind.name == name.trim_start_matches("about-")), "{key}");
        }
    }
}

/// Another name makes another one, and never over one that is there.
#[test]
fn a_copy_is_made_under_a_name_that_is_free_and_with_the_files_its_text_names() {
    let store = Database::in_memory();
    let cat = open(&store, "theme", "Cat");
    // One that ships has no name to be saved under, nothing to take away and no value to set.
    assert_eq!((cat.text[0].some("name"), of(&cat.open, "remove"), cat.values.len()), (None, "", 0));
    let text = cat.text[0].words("text").to_string();
    let keep = |name: &str| saves(&store, "part-text", "x", &[("name", name), ("text", &text)]);
    assert_eq!(keep(""), Err("Give it a name.".into()));
    assert!(keep("Terminal").unwrap_err().starts_with("Terminal is there already."));
    assert_eq!(Opened::read(&store).name, "Cat");
    keep("My Kitten").unwrap();
    let (mine, _) = state::read_theme(&store, "my-kitten").unwrap();
    assert!(!mine.pictures().is_empty() && store.files("themes/my-kitten").len() == mine.pictures().len());
    // Saved again under itself, a line that is gone from the text is a value taken away.
    let without: String = text.lines().filter(|line| !line.starts_with("dark color-accent:")).collect::<Vec<_>>().join("\n");
    assert!(text.contains("dark color-accent:"));
    saves(&store, "part-text", "x", &[("name", "My Kitten"), ("text", &without)]).unwrap();
    assert_eq!(&*shown(&store).text[0].words("text"), without);
    // The one that is worn stays, and the page says why.
    call(&store, "set_preferences", json!({ "theme": "My Kitten" })).unwrap();
    let worn = shown(&store);
    assert_eq!(of(&worn.open, "remove"), "");
    assert!(of(&worn.open, "used-by").contains("the theme shown now"), "{:?}", worn.open);
}

/// An agent of the person's own goes with its chat and its team, and the question says so before.
#[test]
fn the_question_before_an_agent_goes_says_what_goes_with_it() {
    let store = Database::in_memory();
    let text = |more: &str| format!("---\ndescription: Reads.\n{more}---\nRead.\n");
    call(&store, "save", json!({ "kind": "agent", "name": "reader", "text": text("") })).unwrap();
    assert_eq!(of(&open(&store, "agent", "reader").open, "remove-then"), "Its chat and its memory go with it.");
    call(&store, "save", json!({ "kind": "agent", "name": "reader-one", "text": text("team: reader\n") })).unwrap();
    assert_eq!(of(&open(&store, "agent", "reader").open, "remove-then"), "Its chat and its memory go with it, and those it made for its team: reader-one.");
}

/// A preference is a value itself, and a record is found by its object.
#[test]
fn a_preference_is_set_by_itself_and_an_object_opens_its_records() {
    let store = Database::in_memory();
    assert_eq!(open(&store, "preference", "saving").values.len(), 1);
    saves(&store, "part-values", "saving", &[("value", "on")]).unwrap();
    assert_eq!(&*shown(&store).values[0].words("value"), "on");
    assert_eq!(&*line(&open(&store, "preference", ""), "saving").unwrap().words("state"), "yours");
    let object = line(&open(&store, "record", ""), "projects").unwrap().clone();
    assert_eq!((&*object.words("kind"), &*object.words("thing")), ("projects", ""));
    let records = open(&store, "projects", "");
    assert_eq!((of(&records.open, "back-kind"), records.text[0].words("text").contains("title: ")), ("record", true));
    // What is gone meanwhile leaves the things of its kind.
    assert_eq!(open(&store, "projects", "nothing-such").lines, records.lines);
}

/// The page is the person's: a model opens nothing on it, and writes no page with its form.
#[test]
fn a_model_neither_opens_the_page_nor_writes_its_form() {
    use dry_core::engine::Heard;
    let store = Database::in_memory();
    let asks = |tool: &str, with: Value| crate::tools::model::called(&store, tool, with, None);
    for (tool, with) in [
        ("open_part", json!({ "kind": "model" })),
        ("save_data", json!({ "place": "part-text", "values": { "name": "x", "text": "y" } })),
        ("save", json!({ "kind": "page", "name": "mine", "text": "Mine.\n\n## content\n- part-form: part-text\n" })),
        ("save", json!({ "kind": "page", "name": "mine", "text": "Mine.\n\n## content\n- part-value: part-values\n" })),
    ] {
        assert!(matches!(asks(tool, with.clone()), Heard::CameBack { failed: true, .. }), "{tool} {with}");
    }
}

/// One that ships and was taken away is on the list still, and one press has it back.
#[test]
fn one_that_ships_and_was_taken_away_is_put_back_from_the_page() {
    let store = Database::in_memory();
    let ships = open(&store, "projects", "dry");
    assert_eq!(of(&ships.open, "remove-about"), LANGUAGES[0].fill(word::PARTS_DELETE_SHIPPED_ABOUT, &[("name", "dry")]));
    let chord = kinds::named("key").0;
    let chord = (chord.ships)()[0].clone();
    for (kind, name) in [("projects", "dry"), ("key", chord.as_str())] {
        let before = open(&store, kind, name);
        call(&store, "remove", json!({ "kind": kind, "name": name })).unwrap();
        let line = line(&open(&store, kind, ""), name).unwrap().clone();
        assert_eq!((&*line.words("state"), &*line.words("thing")), ("gone", name));
        let gone = open(&store, kind, name);
        assert_eq!((of(&gone.open, "about"), &*gone.text[0].words("save")), (LANGUAGES[0].say(word::PARTS_GONE_ABOUT), "Put back"));
        let text = gone.text[0].words("text").to_string();
        assert_eq!(text, *before.text[0].words("text"), "{name}");
        saves(&store, "part-text", "x", &[("name", name), ("text", &text)]).unwrap();
        assert_eq!(shown(&store).text, before.text, "{name}");
    }
    assert_eq!(shown_line(&store, "projects", "dry"), "shipped");
}

fn shown_line(store: &dyn Store, kind: &str, name: &str) -> String {
    line(&open(store, kind, ""), name).unwrap().words("state").to_string()
}

/// What `--check` lays out has every kind that can be open, and each way one thing can stand.
#[test]
fn the_samples_have_every_kind_and_each_way_a_thing_can_stand() {
    let samples = samples(&Database::in_memory());
    let titles: BTreeSet<&str> = samples.iter().map(|shown| of(&shown.open, "title")).collect();
    for kind in &kinds::EVERY {
        assert!(titles.contains(kind.title(&LANGUAGES[0])), "{}", kind.name);
    }
    for part in ["waits", "remove", "values", "shown", "said"] {
        assert!(samples.iter().any(|shown| !of(&shown.open, part).is_empty()), "{part}");
    }
    assert!(samples.iter().any(|shown| of(&shown.open, "about") == LANGUAGES[0].say(word::PARTS_GONE_ABOUT)));
}

/// What a model is told of a thing in English is not what the page says of it.
#[test]
fn the_page_and_the_permissions_speak_the_persons_language() {
    let store = Database::in_memory();
    for language in LANGUAGES {
        let shown = Shown::of(&store, &Opened { kind: "preference".into(), name: "engine".into() }, language);
        assert_eq!((of(&shown.open, "said"), of(&shown.open, "shown")), (language.say(word::PARTS_NOTHING_SET), ""));
        assert_eq!(&*shown.values[0].words("value"), "", "the box is empty");
        let marks = tools::model::marks_shown(&tools::may::Marks::read(&store), language);
        for kind in &kinds::EVERY {
            let row = marks.iter().find(|row| row.id == format!("see-{}", kind.name)).unwrap();
            assert!(row.words("name").to_lowercase().ends_with(&kind.title(language).to_lowercase()), "{}", kind.name);
            assert_eq!(&*row.words("about"), kind.said(language));
        }
    }
    assert!(call(&store, "read", json!({ "address": "preference/engine" })).unwrap().contains("nothing picked"));
}
