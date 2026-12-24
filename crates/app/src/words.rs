//! The person's own words: what the app and its pages say, where the person
//! says it another way. `state/words/en.md` has only the lines they change,
//! written as `ui/words/en.md` is, and goes over it:
//!
//! ```text
//!   ui/words/en.md (the app's) ──┐
//!                                ├─► over ─► the language the app is in, until the next reload
//!   state/words/en.md (yours) ───┘     │
//!                                      └─► a line with a key the app lacks, or one that lost a {place}:
//!                                          left out, and said with its number; the others hold
//! ```
//!
//! They are read at the start and at every reload, on files and on the
//! database alike, so a word changed shows without a restart. Taking a line
//! away brings the app's word back.
//!
//! One word's address is its language and its key: `word/en#chat.send`.

use chrono::{DateTime, Datelike, Local};
use dry_core::Preferences;
use dry_core::ui::{LANGUAGES, Language, outline, word};

use crate::kinds::{Plan, Step, Thing, Want};
use crate::state;
use crate::store::Store;

/// The folder they are kept in, in the state.
const FOLDER: &str = "words";

/// Where the person's own words in the language `code` are kept.
fn file(code: &str) -> String {
    format!("{FOLDER}/{code}.md")
}

/// The language `code`, or which there are.
fn language(code: &str) -> Result<&'static Language, String> {
    let codes = || LANGUAGES.iter().map(|language| language.code).collect::<Vec<_>>().join(", ");
    LANGUAGES.iter().find(|language| language.code == code).ok_or_else(|| format!("{code}: not a language the app speaks ({})", codes()))
}

/// The language the preferences pick, with the person's own words over it.
pub fn spoken(store: &dyn Store) -> &'static Language {
    let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
    let picked = preferences.look.language.as_deref().and_then(Language::named).unwrap_or(&LANGUAGES[0]);
    let own = own(store, picked.code).ok().flatten().unwrap_or_default();
    picked.over(&file(picked.code), &own).0
}

/// `picked` with the person's own words over it. What cannot be used, in
/// this language or another, is said in `notes`.
pub fn over(store: &dyn Store, picked: &'static Language, notes: &mut Vec<String>) -> &'static Language {
    for name in store.every_file(FOLDER) {
        let code = name.strip_suffix(".md").unwrap_or(&name);
        let problems = language(code).and_then(|language| Ok(language.check(&file(code), &own(store, code)?.unwrap_or_default())));
        notes.extend(problems.unwrap_or_else(|problem| vec![format!("{FOLDER}/{name}: {problem}")]));
    }
    let own = own(store, picked.code).ok().flatten().unwrap_or_default();
    picked.over(&file(picked.code), &own).0
}

/// The one of a word's list, `January, February`, that stands `at` places in.
fn listed(words: &'static str, at: u32) -> &'static str {
    words.split(", ").nth(at as usize).unwrap_or_default()
}

/// A day as the clock says it: `Wednesday, 23 December`.
pub fn today(now: &DateTime<Local>, language: &Language) -> String {
    let (weekday, month) = (listed(language.say(word::DATES_DAYS), now.weekday().num_days_from_monday()), listed(language.say(word::DATES_MONTHS), now.month0()));
    language.fill(word::DATES_TODAY, &[("weekday", weekday), ("day", &now.day().to_string()), ("month", month)])
}

/// A moment, short: `15 Dec, 21:04`.
pub fn moment(then: &DateTime<Local>, language: &Language) -> String {
    let month = listed(language.say(word::DATES_SHORT_MONTHS), then.month0());
    language.fill(word::DATES_MOMENT, &[("day", &then.day().to_string()), ("month", month), ("time", &then.format("%H:%M").to_string())])
}

// ── The kind `word` (`kinds.rs`): a language's words, under its code ─────

/// The languages the app speaks, by code.
pub fn ships() -> Vec<String> {
    LANGUAGES.iter().map(|language| language.code.to_string()).collect()
}

/// Those the person says something in their own way in.
pub fn theirs(store: &dyn Store) -> Vec<String> {
    ships().into_iter().filter(|code| matches!(own(store, code), Ok(Some(_)))).collect()
}

pub fn list() -> Vec<(String, String)> {
    LANGUAGES.iter().map(|language| (language.code.to_string(), language.name.to_string())).collect()
}

/// The person's own words in the language `code`, as written; `None` when
/// they changed none.
fn own(store: &dyn Store, code: &str) -> Result<Option<String>, String> {
    state::read_text(store, &file(code))
}

/// The person's own as written, else all the app's; and what each key says now.
pub fn read(store: &dyn Store, code: &str) -> Result<Thing, String> {
    let ours = language(code)?;
    let own = own(store, code)?;
    let now = ours.over(&file(code), own.as_deref().unwrap_or_default()).0;
    let values = now.every().map(|(key, words)| (key.to_string(), words.to_string())).collect();
    Ok(Thing { text: own.unwrap_or_else(|| ours.text()), values: Some(values), ..Thing::default() })
}

/// What a change would do. A line that says what the app says anyway is not
/// kept, so a whole file saved again holds only what was changed in it; one
/// word set or taken back changes its own line and no other. What the person
/// noted stays, and a file with neither a word nor a note left is taken away.
pub fn plan(store: &dyn Store, code: &str, want: &Want) -> Result<Plan, String> {
    let (ours, file, own) = (language(code)?, file(code), own(store, code)?);
    let mut only = None;
    let text = match want {
        Want::Gone if own.is_none() => return Err(format!("{file}: no word of your own; the app's are used")),
        Want::Gone => String::new(),
        Want::Text { text, .. } => text.clone(),
        Want::Value { key, value } => {
            let (section, name) = key.split_once('.').ok_or_else(|| format!("{key}: a word's key is its section, a dot and its name: chat.send"))?;
            let line = |words: &str| format!("- {name}: {}", words.split_whitespace().collect::<Vec<_>>().join(" "));
            // Checked by itself, so a line beside it that does not fit is no reason to refuse it.
            let alone = outline::set("", section, |_| false, Some(&line(value.as_deref().unwrap_or(ours.of(key).unwrap_or("-")))));
            checked(ours, &file, &alone)?;
            only = Some(key.as_str());
            outline::set(own.as_deref().unwrap_or_default(), section, |one| one == name, value.as_deref().map(line).as_deref())
        }
    };
    if let Want::Text { .. } = want {
        checked(ours, &file, &text)?;
    }
    let text = changed(ours, &text, only);
    if text.is_empty() {
        return Ok(Plan { steps: vec![Step::Remove(file.clone())], said: format!("{file}: taken away; the app's own words are back"), ..Plan::default() });
    }
    Ok(Plan { steps: vec![Step::Write(file.clone(), text.into_bytes())], said: format!("{file}: kept"), ..Plan::default() })
}

fn checked(ours: &'static Language, file: &str, text: &str) -> Result<(), String> {
    let problems = ours.check(file, text);
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// `text` without the lines that say what the app says, nor the sections
/// that then hold nothing; of all this only what is about the key `only`,
/// when there is one. Nothing, when no word and no note is left.
fn changed(ours: &'static Language, text: &str, only: Option<&str>) -> String {
    let (outline, every) = (outline::read(text), text.lines().collect::<Vec<_>>());
    let is_blank = |line: &str| line.trim().is_empty();
    let mut gone = Vec::new();
    for (at, section) in outline.sections.iter().enumerate() {
        let is_meant = |key: &str| only.is_none_or(|only| only == key);
        let says_ours = |line: &&outline::Line| {
            let key = format!("{}.{}", section.name, line.key);
            is_meant(&key) && ours.of(&key).is_some_and(|words| line.value.as_deref() == Some(words))
        };
        gone.extend(section.lines.iter().filter(says_ours).map(|line| line.number));
        let end = outline.sections.get(at + 1).map_or(every.len() + 1, |next| next.number);
        let is_empty = (section.number + 1..end).all(|number| gone.contains(&number) || is_blank(every[number - 1]));
        if is_empty && only.is_none_or(|only| only.split_once('.').is_some_and(|(name, _)| name == section.name)) {
            gone.extend(section.number..end);
        }
    }
    let left: Vec<&str> = every.iter().enumerate().filter(|(at, _)| !gone.contains(&(at + 1))).map(|(_, line)| *line).collect();
    let says_something = |line: &&str| !is_blank(line) && !line.starts_with("## ") && line.trim() != ours.name;
    if left.iter().any(says_something) { left.join("\n").trim_end().to_string() + "\n" } else { String::new() }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::{Database, Files};
    use serde_json::json;

    fn set(store: &dyn Store, code: &str, key: &str, words: Option<&str>) -> Result<(), String> {
        plan(store, code, &Want::Value { key: key.to_string(), value: words.map(str::to_string) })?.run(store).map(drop)
    }

    #[test]
    fn the_persons_own_words_are_in_force_at_a_reload_on_both_stores_and_gone_when_taken_away() {
        let root = std::env::temp_dir().join(format!("dry-words-{}", std::process::id()));
        let files = Files::new(&root);
        for store in [&files as &dyn Store, &Database::in_memory()] {
            let shows = || {
                let loaded = state::load(store, &[]);
                (loaded.look.language.say(word::CHAT_SEND), loaded.ui.page("home").unwrap().title(), loaded.notes)
            };
            assert_eq!(shows(), ("Send", "Home".to_string(), vec![]));
            set(store, "en", "chat.send", Some("Go")).unwrap();
            set(store, "en", "pages.home", Some("My engine")).unwrap();
            assert_eq!(shows(), ("Go", "My engine".to_string(), vec![]));
            assert_eq!(own(store, "en").unwrap().unwrap(), "## chat\n- send: Go\n\n## pages\n- home: My engine\n");
            // Each language has its own.
            crate::tools::call(store, "set_preferences", json!({ "language": "es" })).unwrap();
            assert_eq!(shows().0, "Enviar");
            set(store, "es", "chat.send", Some("Ya")).unwrap();
            assert_eq!(shows().0, "Ya");
            crate::tools::call(store, "set_preferences", json!({ "language": "en" })).unwrap();
            // One word back, then all of them.
            set(store, "en", "chat.send", None).unwrap();
            assert_eq!(shows().0, "Send");
            plan(store, "en", &Want::Gone).unwrap().run(store).unwrap();
            assert_eq!(shows(), ("Send", "Home".to_string(), vec![]));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Every language names every day and month, and `en` as the system's own names have them.
    #[test]
    fn a_day_and_a_moment_are_said_in_the_language_asked_for() {
        use chrono::TimeZone;
        for month in 1..=12 {
            let then = Local.with_ymd_and_hms(2026, month, month + 7, 9, 4, 0).unwrap();
            assert_eq!((today(&then, &LANGUAGES[0]), moment(&then, &LANGUAGES[0])), (then.format("%A, %-d %B").to_string(), then.format("%-d %b, %H:%M").to_string()));
        }
        for language in LANGUAGES {
            let count = |word| language.say(word).split(", ").filter(|name| !name.trim().is_empty()).count();
            assert_eq!([word::DATES_DAYS, word::DATES_MONTHS, word::DATES_SHORT_MONTHS].map(count), [7, 12, 12], "{}", language.name);
        }
        assert_eq!(today(&Local.with_ymd_and_hms(2026, 12, 23, 9, 4, 0).unwrap(), Language::named("es").unwrap()), "miércoles, 23 de diciembre");
    }

    #[test]
    fn a_word_that_does_not_fit_is_refused_and_one_written_by_hand_is_left_out_and_said() {
        let store = Database::in_memory();
        assert_eq!(set(&store, "en", "chat.reading", Some("Reading it")), Err("words/en.md, line 2: `chat.reading` fills in nothing; it must fill in {name}".to_string()));
        assert_eq!(set(&store, "en", "chat.sned", Some("Go")), Err("words/en.md, line 2: `chat.sned`: no word of the app has this key".to_string()));
        assert!(set(&store, "en", "chat.sned", None).is_err());
        assert!(set(&store, "en", "chat.send", Some(" ")).is_err(), "a word says something");
        assert_eq!(set(&store, "xx", "chat.send", Some("Go")), Err(format!("xx: not a language the app speaks ({})", ships().join(", "))));
        assert!(own(&store, "en").unwrap().is_none(), "nothing refused is kept");

        store.write_bytes("words/en.md", b"## chat\n<!-- shorter -->\n- send: Go\n- reading: Reading it\n- stop: Halt\n").unwrap();
        store.write_bytes("words/es.md", b"## chat\n- sned: Ya\n").unwrap();
        store.write_bytes("words/xx.md", b"## chat\n- send: Go\n").unwrap();
        let loaded = state::load(&store, &[]);
        assert_eq!([word::CHAT_SEND, word::CHAT_READING, word::CHAT_STOP].map(|word| loaded.look.language.say(word)), ["Go", "Reading {name}…", "Halt"]);
        assert_eq!(
            loaded.notes,
            [
                "words/en.md, line 4: `chat.reading` fills in nothing; it must fill in {name}".to_string(),
                "words/es.md, line 2: `chat.sned`: no word of the app has this key".to_string(),
                format!("words/xx.md: xx: not a language the app speaks ({})", ships().join(", ")),
            ]
        );
        // One key set leaves the comment, and the line that does not fit, as they were.
        set(&store, "en", "chat.stop", Some("Enough")).unwrap();
        assert_eq!(own(&store, "en").unwrap().unwrap(), "## chat\n<!-- shorter -->\n- send: Go\n- reading: Reading it\n- stop: Enough\n");
    }

    /// What the person noted is theirs: no word set, taken back or saved with the whole file takes it along.
    #[test]
    fn one_word_changed_leaves_every_note_and_every_other_section() {
        let store = Database::in_memory();
        let before = "Mine.\n\n## chat\n<!-- I tried Go here; Send is better -->\n- send: Go\n\n## home\n<!-- to do: ask Ana for the words -->\n\n## pages\n- home: My engine\n";
        store.write_bytes("words/en.md", before.as_bytes()).unwrap();
        let now = || own(&store, "en").unwrap();
        set(&store, "en", "chat.stop", Some("Halt")).unwrap();
        assert_eq!(now().unwrap(), before.replace("- send: Go\n", "- send: Go\n- stop: Halt\n"));
        set(&store, "en", "chat.stop", None).unwrap();
        assert_eq!(now().unwrap(), before);
        // Taken back, and said as the app says it, are the same.
        for words in [None, Some("Send")] {
            store.write_bytes("words/en.md", before.as_bytes()).unwrap();
            set(&store, "en", "chat.send", words).unwrap();
            assert_eq!(now().unwrap(), before.replace("- send: Go\n", ""));
        }
        set(&store, "en", "pages.home", None).unwrap();
        assert_eq!(now().unwrap(), "Mine.\n\n## chat\n<!-- I tried Go here; Send is better -->\n\n## home\n<!-- to do: ask Ana for the words -->\n");
        plan(&store, "en", &Want::text(before)).unwrap().run(&store).unwrap();
        assert_eq!(now().unwrap(), before);
        // Nor does it drop a line of another word that says what the app says; the whole file saved again does.
        let ours = dry_core::ui::LANGUAGES[0].say(word::CHAT_STOP);
        let written = format!("## chat\n- stop: {ours}\n\n## pages\n- home: My engine\n");
        store.write_bytes("words/en.md", written.as_bytes()).unwrap();
        set(&store, "en", "pages.home", Some("Mine")).unwrap();
        assert_eq!(now().unwrap(), written.replace("My engine", "Mine"));
        plan(&store, "en", &Want::text(&written)).unwrap().run(&store).unwrap();
        assert_eq!(now().unwrap(), "## pages\n- home: My engine\n");
        // With no note there is nothing of theirs left.
        plan(&store, "en", &Want::text("## chat\n- send: Go\n")).unwrap().run(&store).unwrap();
        set(&store, "en", "chat.send", None).unwrap();
        assert_eq!(now(), None);
    }

    #[test]
    fn words_of_several_lines_are_kept_as_one() {
        let store = Database::in_memory();
        set(&store, "en", "chat.send", Some("Off\n  you go\n")).unwrap();
        assert_eq!(own(&store, "en").unwrap().unwrap(), "## chat\n- send: Off you go\n");
        assert_eq!(state::load(&store, &[]).look.language.say(word::CHAT_SEND), "Off you go");
    }

    /// The page Every part gives a language's file whole: saved again, only what is said another way is kept.
    #[test]
    fn a_whole_file_saved_again_keeps_only_what_was_changed_in_it() {
        let store = Database::in_memory();
        let whole = read(&store, "es").unwrap().text;
        let save = |text: &str| plan(&store, "es", &Want::text(text)).unwrap().run(&store).unwrap();
        save(&whole);
        assert_eq!(own(&store, "es"), Ok(None));
        save(&whole.replacen("- send: Enviar\n", "- send: Ya\n", 1));
        assert_eq!(own(&store, "es").unwrap().unwrap(), "Español\n\n## chat\n- send: Ya\n");
        let says = |key: &str| read(&store, "es").unwrap().values.unwrap().into_iter().find(|(known, _)| known == key).unwrap().1;
        assert_eq!((says("chat.send").as_str(), says("pages.home").as_str()), ("Ya", "Inicio"));
    }
}
