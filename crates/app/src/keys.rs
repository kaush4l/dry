//! The keys in force, and what a key press does. Which chord does what is
//! written in files (`ui/keys.md`; the core reads them, `dry_core::ui::keys`);
//! here they are read in their three layers, checked against the tools the
//! app really has, and listened for.
//!
//! ```text
//!   ui/keys.md (the app's own) ─┐
//!   themes/<shown>/keys.md ─────┼─► layered ─► in force ─► the object `keys`, the palette's chords
//!   state/keys.md (yours) ──────┘                 │
//!                                                 ▼
//!   a key press ─► pressed ─► who_gets(chord, what has the keyboard) ─┬─ the app: the tool is called, as a press calls it
//!                                                                     ├─ the terminal: nothing here, its program gets it
//!                                                                     └─ nobody: nothing here, as with no keys file
//! ```
//!
//! The person's file is read at the start and at every refresh, like the
//! rest of the state. One with a mistake is left out whole, and each
//! mistake is said among the notices: half a keys file is worse than none.
//!
//! The press is heard before anything else in the window acts on it
//! (`begin`), so a bound chord never also types, and one that is not bound
//! is never touched: in a browser that leaves the browser's own shortcuts
//! as they are, since a page only keeps what it handled.

use std::rc::Rc;

use dry_core::Record;
use dry_core::ui::keys::{self, Binding, Does, Focus, Gets, InForce, Pressed};
use dry_core::ui::{Language, word};
use gpui::{App, Global, Keystroke};

use crate::components::Typed;
use crate::store::Store;
use crate::{events, state, tools};

/// The name the person's own keys are kept as, in the state: `state/keys.md`.
pub const FILE: &str = "keys.md";

/// Where a binding comes from: the app's own file. (One of a theme's says the theme's name.)
pub const OWN: &str = "the app's own";

/// Where a binding comes from: the person's file.
pub const YOURS: &str = "yours";

/// What a terminal says it is to whoever asks what has the keyboard
/// (`terminal/mod.rs` names itself so; `begin` reads it).
pub const TERMINAL: &str = "Terminal";

/// Whether `cmd` is the Command key here: on a Mac, and on a phone or a
/// tablet of Apple's with a keyboard. In a browser the page asks which
/// machine it is on, since one build runs on all of them.
pub fn on_a_mac() -> bool {
    #[cfg(not(target_family = "wasm"))]
    return cfg!(any(target_os = "macos", target_os = "ios"));
    #[cfg(target_family = "wasm")]
    return web_sys::window().and_then(|window| window.navigator().platform().ok()).is_some_and(|platform| platform.starts_with("Mac") || platform.starts_with("iP"));
}

/// The keys in force: the app's own, then those of the theme named
/// `theme`, then the person's, kept in `store`. The person's file is
/// checked as the app's is, and against the tools there are; with a
/// mistake it is left out, and each mistake goes in `notes`.
pub fn in_force(store: &dyn Store, theme: &str, notes: &mut Vec<String>) -> Vec<InForce> {
    let own = dry_core::ui::shipped_keys();
    let themes = dry_core::ui::theme_keys(theme);
    let yours = match state::read_text(store, FILE) {
        Ok(Some(text)) => read(FILE, &text).unwrap_or_else(|problems| {
            notes.extend(problems);
            Vec::new()
        }),
        Ok(None) => Vec::new(),
        Err(problem) => {
            notes.push(problem);
            Vec::new()
        }
    };
    keys::layered(&[(OWN, &own), (theme, &themes), (YOURS, &yours)])
}

/// A keys file read and checked whole: its chords, and its tools against
/// those the app has. Every problem, a line each.
pub fn read(file: &str, text: &str) -> Result<Vec<Binding>, Vec<String>> {
    let bindings = keys::read(file, text)?;
    let problems = keys::check_calls(file, &bindings, &tools::shapes());
    if problems.is_empty() { Ok(bindings) } else { Err(problems) }
}

/// What a binding does, as its file has it: the tool, then what it is
/// called with (`set-preferences page: home`).
pub fn does(does: &Does) -> String {
    let with: String = does.with.iter().map(|(name, words)| format!(" {name}: {words}")).collect();
    format!("{}{with}", does.tool)
}

/// The object `keys`: each binding in force, a record each. What one does is in the palette's words, where it
/// has some.
pub fn records(bound: &[InForce], pages: &[(String, String)], mac: bool, language: &Language) -> Vec<Record> {
    let from = |one: &InForce| match one.from.as_str() {
        OWN => language.say(word::KEYS_OWN).to_string(),
        YOURS => language.say(word::KEYS_YOURS).to_string(),
        theme => language.fill(word::KEYS_THEME, &[("name", theme)]),
    };
    let record = |one: &InForce| {
        let values = [("chord", one.chord.written()), ("keys", one.chord.pressed(mac).shown()), ("does", crate::palette::told(&one.does, pages, language).unwrap_or_else(|| does(&one.does))), ("from", from(one))];
        Record { id: one.chord.written(), values: values.into_iter().map(|(name, words)| (name.to_string(), words)).collect() }
    };
    bound.iter().map(record).collect()
}

/// The keys bound to the tool `tool` (as the app calls it), as this
/// machine's keyboard has them; `None` when no chord is.
pub fn chord_for(bound: &[InForce], tool: &str, mac: bool) -> Option<String> {
    bound.iter().find(|one| keys::as_called(&one.does.tool) == tool).map(|one| one.chord.pressed(mac).shown())
}

/// A key press as the keys files name one: what is held, and the key by
/// its name in a file. `None` for a key no file can name.
pub fn pressed(keystroke: &Keystroke) -> Option<Pressed> {
    let held = keystroke.modifiers;
    let key = keys::key_named(&keystroke.key)?.to_string();
    Some(Pressed { platform: held.platform, control: held.control, alt: held.alt, shift: held.shift, key })
}

/// The keys in force, as the window holds them: read again at each reload.
pub struct CurrentKeys(pub Rc<[InForce]>);

impl Global for CurrentKeys {}

/// Listen for every key press in the window, before anything else acts on
/// it. While the palette is open, its own keys are its own (up, down,
/// Enter, Escape). Then a chord the keys in force give the app
/// (`keys::who_gets`) calls its tool, as a press on a button does, and
/// goes no further. Every other press is left as it was.
pub fn begin(cx: &mut App) {
    cx.intercept_keystrokes(|event, window, cx| {
        if crate::palette::overlay::key(&event.keystroke, window, cx) {
            cx.stop_propagation();
            return;
        }
        let Some(pressed) = pressed(&event.keystroke) else { return };
        let in_terminal = event.context_stack.iter().any(|context| context.contains(TERMINAL));
        let focus = if in_terminal { Focus::Terminal } else { Focus::Elsewhere };
        let Some(bound) = cx.try_global::<CurrentKeys>().map(|keys| keys.0.clone()) else { return };
        let Gets::App(binding) = keys::who_gets(&pressed, focus, on_a_mac(), &bound) else {
            let held = event.keystroke.modifiers;
            return events::person(!held.platform && !held.control, cx);
        };
        let call = binding.does.call();
        cx.stop_propagation();
        // Once this press is done with: the call reads the state again,
        // which is not to happen in the middle of a key being handed out.
        window.defer(cx, move |window, cx| crate::press(call, &Typed::default(), window, cx));
    })
    .detach();
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;

    fn said(bound: &[InForce]) -> Vec<(String, String, String)> {
        bound.iter().map(|one| (one.chord.written(), does(&one.does), one.from.clone())).collect()
    }

    /// The file the app ships binds only tools the app has, each given
    /// what it needs: the build checked its chords, and this its calls.
    #[test]
    fn the_shipped_keys_call_tools_the_app_has_with_what_they_take() {
        let own = dry_core::ui::shipped_keys();
        assert_eq!(keys::check_calls("ui/keys.md", &own, &tools::shapes()), Vec::<String>::new());
        let bound = in_force(&Database::in_memory(), "Default", &mut Vec::new());
        let said = said(&bound);
        assert_eq!(said[0], ("cmd-k".to_string(), "open-palette".to_string(), OWN.to_string()));
        assert_eq!(said[1], ("cmd-j".to_string(), "open-next-waiting".to_string(), OWN.to_string()));
        assert_eq!(said[2], ("cmd-1".to_string(), "set-preferences page: dashboard".to_string(), OWN.to_string()));
        assert!(said.contains(&("cmd-shift-s".to_string(), "start-session kind: shell".to_string(), OWN.to_string())), "{said:?}");
        assert!(said.contains(&("cmd-shift-e".to_string(), "start-instance engine: helper open: home".to_string(), OWN.to_string())), "{said:?}");
        // Closing the window stays the window's: nothing is bound to it.
        assert!(!said.iter().any(|(chord, _, _)| chord == "cmd-w"));
    }

    /// The page Keys says what each key of the app's own does in words, not as the call it makes, and the first
    /// numbers open the pages in the order of their list. (Three have none: they are reached from another.)
    #[test]
    fn what_a_key_does_is_said_in_words() {
        for language in dry_core::ui::LANGUAGES {
            let ui = dry_core::ui::Ui::with(&[], language).0;
            let pages = crate::palette::pages(&ui);
            let bound = in_force(&Database::in_memory(), "Default", &mut Vec::new());
            let shown = records(&bound, &pages, true, language);
            for (one, record) in bound.iter().zip(&shown) {
                assert_ne!(*record.words("does"), *does(&one.does), "{}: {}", language.code, one.chord.written());
            }
            let top: Vec<&String> = pages.iter().filter(|(name, _)| !name.contains('/') && !matches!(name.as_str(), "home" | "instance" | "workspace")).map(|(_, title)| title).collect();
            for (at, title) in top.iter().enumerate() {
                let opens = shown.iter().find(|record| record.id == format!("cmd-{}", at + 1)).map(|record| record.words("does").to_string());
                assert_eq!(opens, Some(language.fill(word::KEYS_OPENS, &[("name", title)])));
            }
        }
    }

    /// A theme the app ships may carry keys of its own: the build checked
    /// their chords, and this their calls, as it does the app's own.
    #[test]
    fn the_keys_a_shipped_theme_carries_call_tools_the_app_has() {
        for parts in dry_core::ui::THEME_PARTS {
            let carried = dry_core::ui::theme_keys(parts.theme);
            assert_eq!(carried.is_empty(), parts.keys.is_none(), "{}", parts.theme);
            assert_eq!(keys::check_calls(&format!("themes/{}/keys.md", parts.theme), &carried, &tools::shapes()), Vec::<String>::new());
        }
        // A theme that carries none, and one the app does not ship, add nothing.
        assert!(dry_core::ui::theme_keys("Default").is_empty() && dry_core::ui::theme_keys("Nowhere").is_empty());
    }

    /// Each page a number opens is a page the app ships, and a kind and
    /// an engine a chord starts are ones it carries: every shipped binding
    /// is called, on a state of its own, and none is refused.
    #[test]
    fn every_shipped_binding_does_what_it_says_when_pressed() {
        for binding in in_force(&Database::in_memory(), "Default", &mut Vec::new()) {
            let store = Database::in_memory();
            store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
            let call = binding.does.call();
            let arguments: serde_json::Value = call.with.iter().map(|(name, given)| (name.to_string(), match given {
                dry_core::ui::Given::Words(words) => serde_json::Value::from(&**words),
                _ => serde_json::Value::Null,
            })).collect();
            let said = tools::call(&store, &call.tool, arguments);
            // With nothing running, the next thing that needs the person is
            // nothing, and it says so.
            match &*call.tool {
                "open_next_waiting" => assert_eq!(said, Err("Nothing needs you now.".to_string())),
                // The workspace of a new state is one empty pane: it can
                // be split, and whatever needs a tab or a second pane
                // says in a sentence that there is none.
                "close_tab" | "show_tab" | "focus_pane" | "move_tab" | "resize_pane" | "only_this_pane" => assert!(said.as_ref().is_err_and(|why| why.ends_with('.')), "{}: {said:?}", binding.chord.written()),
                _ => assert!(said.is_ok(), "{}: {said:?}", binding.chord.written()),
            }
        }
    }

    /// The person's file is read over the app's: a chord bound there
    /// replaces the app's, `nothing` takes one away, and a new one is added.
    #[test]
    fn a_persons_keys_file_is_read_over_the_apps_own() {
        let store = Database::in_memory();
        store.write_bytes(FILE, b"Mine.\n## keys\n- cmd-j: set-preferences\n  - page: server\n- cmd-1: nothing\n- cmd-e: open-palette\n").unwrap();
        let mut notes = Vec::new();
        let bound = said(&in_force(&store, "Default", &mut notes));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(bound[1], ("cmd-j".to_string(), "set-preferences page: server".to_string(), YOURS.to_string()));
        assert!(!bound.iter().any(|(chord, _, _)| chord == "cmd-1"), "{bound:?}");
        assert_eq!(bound.last(), Some(&("cmd-e".to_string(), "open-palette".to_string(), YOURS.to_string())));
        assert_eq!(bound[0].2, OWN);
        // The Keys page lists them as they are in force.
        let listed = records(&in_force(&store, "Default", &mut Vec::new()), &[], true, &dry_core::ui::LANGUAGES[0]);
        assert_eq!((&*listed[1].words("keys"), &*listed[1].words("from")), ("cmd-j", YOURS));
        assert_eq!(&*records(&in_force(&store, "Default", &mut Vec::new()), &[], false, &dry_core::ui::LANGUAGES[0])[1].words("keys"), "ctrl-j");
    }

    /// A file of the person's with a mistake binds nothing, and every
    /// mistake is said: a chord written wrong, a tool there is none of, an
    /// argument missing.
    #[test]
    fn a_persons_keys_file_with_a_mistake_is_left_out_and_says_why() {
        let wrong = |text: &str| {
            let store = Database::in_memory();
            store.write_bytes(FILE, text.as_bytes()).unwrap();
            let mut notes = Vec::new();
            let bound = in_force(&store, "Default", &mut notes);
            assert_eq!(bound.len(), dry_core::ui::shipped_keys().len(), "only the app's own are in force");
            notes
        };
        assert_eq!(wrong("Mine.\n## keys\n- cmd-kk: open-palette\n").len(), 1);
        assert_eq!(wrong("Mine.\n## keys\n- cmd-e: open-the-pod-bay-doors\n"), ["keys.md, line 3: `cmd-e`: open-the-pod-bay-doors: no tool by that name (`dry --tools` lists them)"]);
        assert_eq!(wrong("Mine.\n## keys\n- cmd-e: start-session\n"), ["keys.md, line 3: `cmd-e`: start-session needs `kind`"]);
        assert_eq!(wrong("Mine.\n## keys\n- cmd-e: open-running\n  - which: shell-1\n"), ["keys.md, line 3: `cmd-e`: open-running takes no `which` (id)", "keys.md, line 3: `cmd-e`: open-running needs `id`"]);
        assert_eq!(wrong("Mine.\n## keys\n- cmd-w: open-palette\n"), ["keys.md, line 3: `cmd-w`: kept by the app: it closes the window"]);
    }

    /// A key press is named as a file names it, whatever the toolkit calls
    /// the key.
    #[test]
    fn a_key_press_reads_as_the_chord_a_file_writes() {
        let press = |written: &'static str| pressed(&Keystroke::parse(written).unwrap()).map(|pressed| pressed.shown());
        assert_eq!(press("cmd-k").as_deref(), Some("cmd-k"));
        assert_eq!(press("ctrl-shift-s").as_deref(), Some("ctrl-shift-s"));
        assert_eq!(pressed(&Keystroke::parse("cmd-,").unwrap()).map(|pressed| pressed.key).as_deref(), Some("comma"));
        // Read back, it is the chord the file bound, on a Mac and off one.
        let bound = in_force(&Database::in_memory(), "Default", &mut Vec::new());
        let gets = |written: &'static str, focus: Focus, mac: bool| match keys::who_gets(&pressed(&Keystroke::parse(written).unwrap()).unwrap(), focus, mac, &bound) {
            Gets::App(binding) => binding.does.tool.clone(),
            Gets::Terminal => "the terminal".to_string(),
            Gets::Nobody => "nobody".to_string(),
        };
        assert_eq!(gets("cmd-k", Focus::Elsewhere, true), "open-palette");
        assert_eq!(gets("cmd-k", Focus::Terminal, true), "open-palette");
        assert_eq!(gets("ctrl-k", Focus::Elsewhere, false), "open-palette");
        assert_eq!(gets("ctrl-k", Focus::Terminal, false), "the terminal");
        assert_eq!(gets("ctrl-k", Focus::Terminal, true), "the terminal");
        assert_eq!(gets("ctrl-k", Focus::Elsewhere, true), "nobody");
        assert_eq!(gets("cmd-w", Focus::Elsewhere, true), "nobody");
    }
}
