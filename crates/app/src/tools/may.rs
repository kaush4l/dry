//! Who may call each tool of the app's table: the one mark every tool has.
//!
//! A person calls any tool: a press, a key, the palette, the command line.
//! A model is another matter. An engine's model reaches the table through
//! `app-tools` and `app-call` (`dry_core::engine::app`), and each call it
//! makes passes `model.rs`, which looks the tool's mark up here:
//!
//! | mark     | a model's call | which tools |
//! |----------|----------------|-------------|
//! | `open`   | runs           | what only looks (the components, a theme or a page as text, what the palette lists, an instance's servers), and what the same tool puts back at once: the page, theme, variation, font and pet shown, and the workspace's panes and tabs |
//! | `asks`   | runs after the person's yes, each time, shown what would change | what writes a file the app is built from (a page, a component, an object, a pet, a theme, the keys) or a record it keeps; what starts, tells, stops or removes an instance or a session, or reads a session's screen |
//! | `person` | refused, always, under any engine file or setting | what decides who may reach this machine (the server's switch, the `allow_*` switches, pairing, devices, connecting to a server, its sessions), which model is asked and with what key, the yes or no to an instance's question, and any tool nobody marked |
//!
//! A tool with no mark here is the person's: a new tool is closed to every
//! model until someone decides, and a test below fails until they do.
//!
//! Why `answer_instance` is the person's above all: the yes it gives is
//! the one guard on a command an instance runs. A model that could give
//! it would answer its own questions, and every `asks` here would be worth
//! nothing.
//!
//! Two calls ask though their tool is `open`, and one does not though its
//! tool `asks`: what starts a program follows where the program runs, as
//! `run-command` does (`model.rs` says how).

/// Who may call a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum May {
    /// A model may call it freely.
    Open,
    /// A model may call it after the person's yes, each time.
    Asks,
    /// Never a model's.
    Person,
}

use May::{Asks, Open, Person};

/// Every tool's mark, in name order.
const MARKS: &[(&str, May)] = &[
    // A program on this computer kept as a model: it runs as the person.
    ("add_command_model", Person),
    ("allow_answering", Person),
    ("allow_machine_network", Person),
    ("allow_opening_sessions", Person),
    ("allow_seeing_sessions", Person),
    ("allow_starting", Person),
    ("allow_typing", Person),
    ("answer_instance", Person),
    // A terminal on another machine, typed into from here.
    ("attach_session", Person),
    ("change_model", Person),
    ("close_tab", Open),
    // Keeps the change `save_ui` left waiting: it writes the file.
    ("confirm_ui", Asks),
    ("connect_by_link", Person),
    ("delete_machine_disk", Person),
    // Drops a waiting change, which may be the person's own.
    ("discard_ui", Asks),
    ("disconnect", Person),
    // Asks another machine, the server this app is paired with.
    ("far_sessions", Person),
    ("fetch_web_client", Person),
    ("focus_pane", Open),
    ("forget_device", Person),
    ("go_to", Open),
    ("grant_device", Person),
    ("keep_model", Person),
    ("list_components", Open),
    ("list_mcp", Open),
    ("look_at_models", Person),
    ("look_at_server", Person),
    ("move_tab", Open),
    ("only_this_pane", Open),
    ("open_in_workspace", Open),
    // "The next thing that needs you": the person's own way round, and
    // what it opens is not known before it runs.
    ("open_next_waiting", Person),
    ("open_palette", Open),
    ("open_running", Open),
    ("pair_device", Person),
    ("pair_with_server", Person),
    // Changes the main page, and nothing takes a component off again.
    ("place_component", Asks),
    // What a terminal shows may hold what the person typed there.
    ("read_session", Asks),
    ("remove_session", Asks),
    ("remove_theme", Asks),
    ("reset_page", Person),
    ("resize_pane", Open),
    ("retry_instance", Asks),
    // The person's records: one changed or removed is not put back.
    ("save_data", Asks),
    ("save_keys", Asks),
    ("save_model", Person),
    ("save_theme", Asks),
    ("save_ui", Asks),
    // Telling an instance is typing into one: its file tools ask nobody.
    ("say_to_instance", Asks),
    ("serve", Person),
    ("set_preferences", Open),
    // Writes a theme of the person's own.
    ("set_wallpaper", Asks),
    ("share_theme", Open),
    ("share_ui", Open),
    ("shorten_instance", Asks),
    ("show_tab", Open),
    ("split_pane", Open),
    ("start_instance", Asks),
    ("start_run", Asks),
    ("start_session", Asks),
    ("stop_instance", Asks),
    ("stop_kernel", Asks),
    ("stop_session", Asks),
    ("web_client", Open),
];

/// The mark of the tool `name`, as the app calls it. One with no mark is
/// the person's: nothing is open to a model by being forgotten.
pub fn of(name: &str) -> May {
    marked(name).unwrap_or(Person)
}

/// The mark written for `name`, if one is.
fn marked(name: &str) -> Option<May> {
    MARKS.iter().find(|(tool, _)| *tool == name).map(|(_, may)| *may)
}

impl May {
    /// The mark in a word, as the table above writes it: what `dry --tools`
    /// prints beside each tool.
    // (A browser page prints no list.)
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub fn word(self) -> &'static str {
        match self {
            Open => "open",
            Asks => "asks",
            Person => "person",
        }
    }
}

// They read the tool table, which a browser lists too; run on the desktop.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    /// A new tool with no mark fails here, by name, until it is given one.
    #[test]
    fn every_tool_of_the_table_has_a_mark_and_every_mark_a_tool() {
        let tools: Vec<&str> = super::super::list().iter().map(|tool| tool.name).collect();
        let unmarked: Vec<&&str> = tools.iter().filter(|name| marked(name).is_none()).collect();
        assert!(unmarked.is_empty(), "no mark says who may call {unmarked:?}: add each to MARKS in tools/may.rs (open, asks or person)");
        let gone: Vec<&str> = MARKS.iter().map(|(name, _)| *name).filter(|name| !tools.contains(name)).collect();
        assert!(gone.is_empty(), "MARKS names tools the table does not have: {gone:?}");
        let names: Vec<&str> = MARKS.iter().map(|(name, _)| *name).collect();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(names, sorted, "MARKS is in name order, each tool once");
    }

    /// Until then it is the person's: closed to every model.
    #[test]
    fn a_tool_nobody_marked_is_the_persons() {
        assert_eq!(of("a_tool_added_tomorrow"), Person);
        assert_eq!(of(""), Person);
    }

    /// What the owner named as never a model's, by name: a change of mark
    /// for one of these is a decision, and fails here first.
    #[test]
    fn the_switches_pairing_models_and_answers_are_the_persons() {
        let persons = ["allow_answering", "allow_opening_sessions", "allow_seeing_sessions", "allow_starting", "allow_typing", "serve", "pair_device", "forget_device", "connect_by_link", "look_at_server", "pair_with_server", "disconnect", "save_model", "keep_model", "look_at_models", "add_command_model", "change_model", "answer_instance"];
        for name in persons {
            assert_eq!(of(name), Person, "{name}");
        }
        // Whatever is named allow_ is one of the switches, now and later.
        for (name, may) in MARKS.iter().filter(|(name, _)| name.starts_with("allow_")) {
            assert_eq!(*may, Person, "{name}");
        }
        // What writes a file the app is built from, or starts or ends something, asks.
        for name in ["save_ui", "confirm_ui", "save_theme", "save_keys", "start_session", "start_instance", "say_to_instance", "stop_session", "remove_session", "stop_instance", "stop_kernel"] {
            assert_eq!(of(name), Asks, "{name}");
        }
        for name in ["set_preferences", "list_components", "share_theme", "share_ui", "split_pane", "open_in_workspace"] {
            assert_eq!(of(name), Open, "{name}");
        }
    }
}
