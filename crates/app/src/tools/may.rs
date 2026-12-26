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
//! | `asks`   | runs after the person's yes, each time, shown what would change | what writes a file the app is built from (a page, a component, an object, a pet, a theme, the keys) or a record it keeps; what starts, tells, stops or removes an instance or a session, or reads a session's screen or a quest's words |
//! | `person` | refused, always, under any engine file or setting | what decides who may reach this machine (the server's switch, the `allow_*` switches, pairing, devices, connecting to a server, its sessions), where the chat's agents run commands and whether they ask first, which model is asked and with what key, how the app hears the person, the yes or no to an instance's question, and any tool nobody marked |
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
//!
//! The table is as the app ships it. The person changes a mark on the page
//! Permissions, within these bounds, and `Marks` is the table as they have it:
//!
//! | shipped  | the person may make it |
//! |----------|------------------------|
//! | `open`   | stricter: `asks` or `person`, and back |
//! | `asks`   | stricter: `person`; or `open`, and back |
//! | `person` | nothing else: no setting, and no file edited by hand, opens it |
//!
//! ```text
//!   Permissions ─► tool-marks (ui/objects) ─► set_mark ─► the preferences, `## marks` ─► Marks::read(store) ─► model.rs
//!                                   (a model's call is refused)                               └► keep_in_force: a chat's replies
//! ```
//!
//! What cannot be read is never a way in: a mark that is no mark is `person`, and of two lines for one
//! tool the stricter counts. While the preferences hold anything that is not used (a line nobody can
//! read, a section or a tool by no name there is), what was made stricter may be in it: every `open`
//! tool asks, and the notices say which line it is (`Marks::notes`).

use dry_core::ui::{Language, Word, word};
use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

use dry_core::ui::keys::as_called;
use dry_core::{Document, Preferences};
use serde_json::Value;

use crate::{kinds, state};
use crate::store::Store;

/// Who may call a tool.
/// From the most open to the strictest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum May {
    /// A model may call it freely.
    Open,
    /// A model may call it after the person's yes, each time.
    Asks,
    /// Never a model's.
    Person,
}

use May::{Asks, Open, Person};

/// The mark of every tool that is not judged by the kind of what it is for (`kinds.rs`), in name order.
const MARKS: &[(&str, May)] = &[
    ("allow_answering", Person),
    ("allow_machine_network", Person),
    ("allow_opening_sessions", Person),
    ("allow_seeing_sessions", Person),
    ("allow_starting", Person),
    ("allow_typing", Person),
    ("answer_instance", Person),
    // What a mission says to and hears from the person is theirs alone: an agent that could begin, answer or
    // widen one would give itself a yes.
    ("answer_mission", Person),
    // A terminal on another machine, typed into from here.
    ("attach_session", Person),
    ("begin_mission", Person),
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
    ("forget_mission", Person),
    ("go_on_with_mission", Person),
    ("go_to", Open),
    ("grant_device", Person),
    ("list_mcp", Open),
    ("look_at_models", Person),
    ("look_at_server", Person),
    ("missions", Asks),
    ("move_tab", Open),
    ("only_this_pane", Open),
    // A program in a terminal has all of the person's rights.
    ("open_in_terminal", Person),
    ("open_in_workspace", Open),
    // "The next thing that needs you": the person's own way round, and
    // what it opens is not known before it runs.
    ("open_next_waiting", Person),
    ("open_palette", Open),
    // The page is the person's: its form keeps what is open there.
    ("open_part", Person),
    ("open_quest", Asks),
    ("open_running", Open),
    ("pair_device", Person),
    ("pair_with_server", Person),
    // Has the system ask the person for the microphone, or for notices.
    ("permission", Person),
    // Changes the main page, and nothing takes a component off again.
    ("place_component", Asks),
    // What a terminal shows may hold what the person typed there.
    ("read_session", Asks),
    ("remove_session", Asks),
    ("reset_page", Person),
    ("resize_pane", Open),
    ("retry_instance", Asks),
    // Telling an instance is typing into one: its file tools ask nobody.
    ("run_made", Person),
    // A tool of the person's own, a program of theirs: asked about until they let its file run (`own.rs`).
    ("run_tool", Asks),
    ("say_to_instance", Asks),
    ("say_to_mission", Person),
    ("serve", Person),
    // Where the agents run commands, and whether they ask first: a model
    // that could set it would take its own guard away.
    ("set_agents_work", Person),
    // Who may call what: a model that could set it would open every door.
    ("set_mark", Person),
    // What listens to the person, and whether the sound leaves this device.
    ("set_voice", Person),
    // Writes a theme of the person's own.
    ("set_wallpaper", Asks),
    ("shorten_instance", Asks),
    ("show_done_quests", Open),
    ("show_tab", Open),
    // A press on the dashboard: it lets the tool run from then on.
    ("show_tool", Person),
    ("split_pane", Open),
    ("start_instance", Asks),
    ("start_run", Asks),
    ("start_session", Asks),
    ("stop_instance", Asks),
    ("stop_kernel", Asks),
    ("stop_mission", Person),
    ("stop_run", Person),
    ("stop_session", Asks),
    ("web_client", Open),
];

/// The mark `name` ships with: a tool, as the app calls it, or a kind's, `change page`. One with no
/// mark is the person's: nothing is open to a model by being forgotten.
/// What a model's call is judged by is `Marks::judge`.
pub fn shipped(name: &str) -> May {
    let of_the_call = || of_the_call(name).iter().filter_map(|mark| marked(mark)).min();
    marked(name).or_else(of_the_call).unwrap_or(Person)
}

/// The mark written for `name`, if one is.
fn marked(name: &str) -> Option<May> {
    let own = || MARKS.iter().find(|(tool, _)| *tool == name).map(|(_, may)| *may);
    of_a_kind(name).or_else(own).or_else(|| covered(name).iter().map(|mark| shipped(mark)).max())
}

/// What a kind declares of `see page`, `change page` or `remove page`.
fn of_a_kind(name: &str) -> Option<May> {
    let (verb, kind) = name.split_once(' ')?;
    let kind = kinds::EVERY.iter().find(|one| one.name == kind)?;
    match verb {
        "see" => Some(kind.see),
        "change" => Some(kind.change),
        "remove" => kind.calls.contains(&kinds::Does::Remove).then_some(kind.change),
        _ => None,
    }
}

/// The kinds' marks that came in place of an old tool's own.
fn covered(tool: &str) -> &'static [&'static str] {
    kinds::OLD.iter().find(|(old, ..)| *old == tool).map_or(&[], |(_, _, marks)| marks)
}

/// The kinds' marks one of the five calls may be judged by.
fn of_the_call(tool: &str) -> Vec<String> {
    let Some((_, does)) = kinds::CALLS.iter().find(|(name, _)| *name == tool) else { return Vec::new() };
    let verb = match does {
        kinds::Does::List | kinds::Does::Read => "see",
        kinds::Does::Save | kinds::Does::Set => "change",
        kinds::Does::Remove => "remove",
    };
    kinds::EVERY.iter().filter(|kind| kind.calls.contains(does)).map(|kind| format!("{verb} {}", kind.name)).collect()
}

/// Every mark there is: to see each kind, to change it and to remove one of it, where it has that; then each tool's own.
pub fn every() -> Vec<String> {
    let of_kinds = kinds::EVERY.iter().flat_map(|kind| {
        let is_changed = kind.calls.iter().any(|does| !matches!(does, kinds::Does::List | kinds::Does::Read));
        let goes = kind.calls.contains(&kinds::Does::Remove);
        [Some("see"), is_changed.then_some("change"), goes.then_some("remove")].into_iter().flatten().map(|verb| format!("{verb} {}", kind.name))
    });
    of_kinds.chain(MARKS.iter().map(|(name, _)| *name).filter(|name| !kinds::is_hidden(name)).map(str::to_string)).collect()
}

/// A mark's name as it is written here: a tool's with `_` between its words, a kind's with a space.
pub fn as_marked(name: &str) -> String {
    let tool = as_called(name.trim());
    let of_kind = tool.replace('_', " ");
    if marked(&tool).is_none() && of_a_kind(&of_kind).is_some() { of_kind } else { tool }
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

    /// Every mark, by the words the person picks it by and the preferences keep.
    pub const EVERY: [(May, &str, Word); 3] = [
        (Open, "freely", word::PICKS_FREELY),
        (Asks, "asks", word::PICKS_ASKS),
        (Person, "never", word::PICKS_NEVER),
    ];

    pub fn picked(self) -> &'static str {
        May::EVERY.iter().find(|(one, ..)| *one == self).map_or("never", |(_, words, _)| words)
    }

    pub fn named(words: &str) -> Option<May> {
        May::EVERY.iter().find(|(_, one, _)| dry_core::plain(one) == dry_core::plain(words)).map(|(one, ..)| *one)
    }
}

/// The marks as the person has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    /// Those they changed. A mark that is no mark is kept as the strictest.
    own: BTreeMap<String, May>,
    /// Not all of the preferences can be read, so what the person made stricter is not known.
    is_lost: bool,
}

impl Marks {
    /// The marks in the preferences of `store`.
    pub fn read(store: &dyn Store) -> Marks {
        let Some(found) = store.read(state::PREFERENCES) else { return Marks::default() };
        // (What is no preference is noted there: a section by another name, a mark in the wrong one.)
        let is_used = found.notes.is_empty() && Preferences::from_tree(found.tree.clone()).notes.is_empty();
        let mut marks = Marks { is_lost: !is_used, ..Marks::default() };
        match found.tree.get("marks") {
            None | Some(Value::Null) => {}
            Some(Value::Object(kept)) => {
                for (tool, words) in kept {
                    marks.hear(tool, words.as_str());
                }
            }
            _ => marks.is_lost = true,
        }
        marks
    }

    /// One line of theirs.
    fn hear(&mut self, tool: &str, words: Option<&str>) {
        let (tool, mark) = (as_marked(tool), words.and_then(May::named).unwrap_or(Person));
        self.is_lost |= marked(&tool).is_none();
        let stricter = self.own.get(&tool).map_or(mark, |other| mark.max(*other));
        self.own.insert(tool, stricter);
    }

    /// What the person is told of the marks they wrote: those of no tool. (Of the rest that is not
    /// used, the preferences' own notes say it.)
    pub fn notes(&self) -> Vec<String> {
        let unknown = self.own.keys().filter(|tool| marked(tool).is_none());
        unknown.map(|tool| format!("[marks] {tool}: the app has no tool by that name. Until the line is put right or taken out, an agent asks you before each tool that you had left free")).collect()
    }

    /// The mark `name` now. An old tool's own mark, written before the kinds had theirs, stands in for a
    /// kind's while none is written for that, and only for what that tool did; the stricter, of several. Who
    /// may not change a kind takes none of it away either, unless its own mark says so.
    pub fn of(&self, name: &str) -> May {
        let of_the_call = of_the_call(name);
        if !of_the_call.is_empty() {
            // (Listed for a model while there is a kind it may be called on.)
            return of_the_call.iter().map(|mark| self.of(mark)).min().unwrap_or(Person);
        }
        if !covered(name).is_empty() {
            return covered(name).iter().map(|mark| self.of(mark)).max().unwrap_or(Person);
        }
        let own = self.own.get(name).copied().or_else(|| self.stands_in(name).max(self.is_closed_with(name)));
        match (shipped(name), own) {
            (Person, _) => Person,
            (Open, None) if self.is_lost => Asks,
            (_, Some(own)) => own,
            (shipped, None) => shipped,
        }
    }

    /// What the old tools' marks say of a kind's.
    fn stands_in(&self, name: &str) -> Option<May> {
        kinds::OLD.iter().filter(|(_, _, marks)| marks.contains(&name)).filter_map(|(old, ..)| self.own.get(*old).copied()).max()
    }

    /// The mark that `change theme` has made stricter, for `remove theme`.
    fn is_closed_with(&self, name: &str) -> Option<May> {
        let changes = self.own.get(&format!("change {}", name.strip_prefix("remove ")?)).copied();
        changes.filter(|mark| *mark > shipped(name))
    }

    /// How this call of a model's is judged: by its tool's mark, or by those of the kind of what it is for.
    /// One that leaves the kind open is the person's.
    pub fn judge(&self, tool: &str, with: &Value) -> Judged {
        let Some(by) = kinds::marks_of(tool, with) else { return Judged { by: Vec::new(), may: Person, ships: Person } };
        let of = |mark: fn(&Marks, &str) -> May| by.iter().map(|name| mark(self, name)).max().unwrap_or(Open);
        Judged { may: of(Marks::of), ships: of(|_, name| shipped(name)), by }
    }
}

/// What a call is judged by.
#[derive(Debug, PartialEq)]
pub struct Judged {
    /// The marks' names: `change page`.
    pub by: Vec<String>,
    pub may: May,
    pub ships: May,
}

impl Judged {
    /// What is judged, as it is said to a person and to a model: the tool; the kind's mark, for one of the
    /// calls all kinds have.
    pub fn name<'a>(&'a self, tool: &'a str) -> &'a str {
        let is_of_all = kinds::CALLS.iter().any(|(name, _)| *name == tool);
        self.by.first().filter(|_| is_of_all).map_or(tool, String::as_str)
    }

    /// The person made it stricter than it ships.
    pub fn is_tightened(&self) -> bool {
        self.may > self.ships
    }

    /// The person lets it run where it ships asking.
    pub fn is_loosened(&self) -> bool {
        (self.ships, self.may) == (Asks, Open)
    }
}

/// The mark the person picks for the tool `name` by `words`. `Err`: it is not theirs to change.
fn picked(name: &str, words: &str) -> Result<May, String> {
    let ships = marked(name).ok_or_else(|| match of_the_call(name).is_empty() {
        true => format!("{name}: the app has no tool by that name"),
        false => format!("{name}: it is judged by the kind of what it is for: {}", of_the_call(name).join(", ")),
    })?;
    if ships == Person {
        return Err(format!("{name}: it is yours alone, and stays so: no agent is ever let do it"));
    }
    let every = || May::EVERY.map(|(_, words, _)| words).join(", ");
    May::named(words).ok_or_else(|| format!("{words:?}: an agent does it {}", every()))
}

/// Write what the person picked for `name`, where it is not so without a line: an old tool's name marks
/// what it did of each kind it was for.
pub fn mark(own: &mut BTreeMap<String, String>, name: &str, words: &str) -> Result<(), String> {
    let name = as_marked(name);
    let marks: Vec<String> = if covered(&name).is_empty() { vec![name] } else { covered(&name).iter().map(|mark| mark.to_string()).collect() };
    for mark in marks {
        let picked = picked(&mark, words)?;
        own.retain(|name, _| as_marked(name) != mark);
        let mut rest = Marks::default();
        own.iter().for_each(|(name, words)| rest.hear(name, Some(words)));
        if rest.of(&mark) != picked {
            own.insert(mark, picked.picked().to_string());
        }
    }
    Ok(())
}

/// What a call shown to the person does, in the language the app speaks: `run start_session`, `change pages`.
pub fn does(name: &str, language: &Language) -> String {
    let word = match name.split_once(' ') {
        Some(("see", _)) => word::INSTANCES_SEE,
        Some(("remove", _)) => word::INSTANCES_REMOVE,
        _ => word::INSTANCES_CHANGE,
    };
    match name.split_once(' ').filter(|_| of_a_kind(name).is_some()) {
        Some((_, kind)) => language.fill(word, &[("kind", &kinds::named(kind).0.title(language).to_lowercase())]),
        None => language.fill(word::INSTANCES_RUN, &[("tool", name)]),
    }
}

/// The marks as the app read them last, for what judges a model's words with
/// no store at hand: a chat's reply, on the thread its agent works on.
static IN_FORCE: RwLock<Marks> = RwLock::new(Marks { own: BTreeMap::new(), is_lost: false });

/// Every time the app reads its state.
pub fn keep_in_force(marks: Marks) {
    *IN_FORCE.write().unwrap_or_else(PoisonError::into_inner) = marks;
}

pub fn in_force() -> Marks {
    IN_FORCE.read().unwrap_or_else(PoisonError::into_inner).clone()
}

// They read the tool table, which a browser lists too; run on the desktop.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use serde_json::json;
    use crate::store::Database;

    /// A new tool with no mark fails here, by name, until it is given one.
    #[test]
    fn every_tool_of_the_table_has_a_mark_and_every_mark_a_tool() {
        let tools: Vec<&str> = super::super::list().iter().map(|tool| tool.name).collect();
        let unmarked: Vec<&&str> = tools.iter().filter(|name| marked(name).is_none() && of_the_call(name).is_empty()).collect();
        assert!(unmarked.is_empty(), "no mark says who may call {unmarked:?}: add each to MARKS in tools/may.rs (open, asks or person)");
        let gone: Vec<&str> = MARKS.iter().map(|(name, _)| *name).filter(|name| super::super::entry(name).is_none()).collect();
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
        assert_eq!(shipped("a_tool_added_tomorrow"), Person);
        assert_eq!(shipped(""), Person);
    }

    /// What the owner named as never a model's, by name: a change of mark
    /// for one of these is a decision, and fails here first.
    #[test]
    fn the_switches_pairing_models_and_answers_are_the_persons() {
        let persons = ["allow_answering", "allow_opening_sessions", "allow_seeing_sessions", "allow_starting", "allow_typing", "serve", "pair_device", "forget_device", "connect_by_link", "look_at_server", "pair_with_server", "disconnect", "save_model", "look_at_models", "add_command_model", "change_model", "answer_instance", "set_agents_work", "set_mark", "permission"];
        for name in persons {
            assert_eq!(shipped(name), Person, "{name}");
        }
        // Whatever is named allow_ is one of the switches, now and later.
        for (name, may) in MARKS.iter().filter(|(name, _)| name.starts_with("allow_")) {
            assert_eq!(*may, Person, "{name}");
        }
        // What writes a file the app is built from, or starts or ends something, asks.
        for name in ["save_ui", "confirm_ui", "save_theme", "save_keys", "start_session", "start_instance", "say_to_instance", "stop_session", "remove_session", "stop_instance", "stop_kernel", "open_quest", "read_session"] {
            assert_eq!(shipped(name), Asks, "{name}");
        }
        for name in ["set_preferences", "list_components", "share_theme", "share_ui", "split_pane", "open_in_workspace"] {
            assert_eq!(shipped(name), Open, "{name}");
        }
    }

    fn marks(text: &str) -> Marks {
        let store = Database::in_memory();
        store.write(state::PREFERENCES, None, &serde_json::from_str(text).unwrap(), &Value::Null).unwrap();
        Marks::read(&store)
    }

    #[test]
    fn a_mark_is_made_stricter_or_loosened_where_it_ships_asking_and_one_of_the_persons_never() {
        let marks = marks(r#"{ "marks": { "set_preferences": "never", "share-ui": "asks", "save_theme": "freely", "save_ui": "never", "allow_typing": "freely", "answer_instance": "asks" } }"#);
        for (tool, mark) in [("set_preferences", Person), ("share_ui", Asks), ("save_theme", Open), ("save_ui", Person), ("allow_typing", Person), ("answer_instance", Person), ("save_keys", Asks), ("split_pane", Open)] {
            assert_eq!(marks.of(tool), mark, "{tool}");
        }
        let judge = |tool: &str| marks.judge(tool, &json!({ "kind": "page" }));
        assert!(judge("save_ui").is_tightened() && judge("share_ui").is_tightened() && !judge("save_theme").is_tightened() && !judge("allow_typing").is_tightened());
        assert!(judge("save_theme").is_loosened() && !judge("split_pane").is_loosened() && !judge("allow_typing").is_loosened());
    }

    /// The marks people have, of the tools there were for each kind: every one of them, at every value, is
    /// that of the kinds it was for, until those have their own.
    #[test]
    fn an_old_mark_stands_in_for_its_kinds_until_they_have_their_own() {
        for (old, _, covered) in kinds::OLD {
            for (may, words, _) in May::EVERY {
                let one = marks(&json!({ "marks": { old: words } }).to_string());
                assert!(!one.is_lost, "{old}: not known any more");
                for mark in covered {
                    // (What only the person changes, no mark opens.)
                    let expected = if shipped(mark) == Person { Person } else { may };
                    assert_eq!(one.of(mark), expected, "{old}: {words}, for {mark}");
                    let own = marks(&json!({ "marks": { old: words, *mark: "asks" } }).to_string());
                    assert_eq!(own.of(mark), if shipped(mark) == Person { Person } else { Asks }, "{old}: {words}, over its own {mark}");
                }
                // And no other kind's is touched by it.
                for other in every().iter().filter(|name| !covered.contains(&name.as_str()) && **name != old) {
                    assert_eq!(one.of(other), shipped(other), "{old}: {words}, for {other}");
                }
            }
        }
        // Who may not change a kind takes none of it away, but where that has a mark of its own.
        let closed = marks(r#"{ "marks": { "change theme": "never", "change page": "never", "remove page": "asks", "change pet": "freely" } }"#);
        assert_eq!(["remove theme", "remove page", "remove pet"].map(|name| closed.of(name)), [Person, Asks, Asks]);
        // Of two that stand in for one, the stricter.
        let two = marks(r#"{ "marks": { "share_ui": "freely", "list_components": "never" } }"#);
        assert_eq!((two.of("see page"), two.of("see pet"), two.of("see element")), (Person, Open, Person));
    }

    /// What each old tool did, as a call of today; the tools as they shipped. All there is of a kind and is not
    /// here, no tool did.
    fn as_it_was(does: &str, kind: &str) -> &'static [&'static str] {
        match (does, kind) {
            ("save" | "remove", "page" | "component" | "object" | "pet" | "list") => &["save_ui"],
            ("read", "page" | "component" | "object" | "pet" | "list") => &["share_ui"],
            ("list", "page" | "component" | "object" | "element" | "list") | ("read", "element") => &["list_components"],
            ("save" | "set", "theme") => &["save_theme"],
            ("remove", "theme") => &["remove_theme"],
            ("read", "theme") => &["share_theme"],
            ("save" | "set" | "unset" | "remove", "key") => &["save_keys"],
            ("save" | "set" | "unset" | "remove", "prompt") => &["save_prompt"],
            ("save" | "set" | "unset" | "remove", "record") => &["save_data"],
            ("save" | "set" | "unset" | "remove", "model") => &["save_model"],
            ("set", "preference") => &["set_preferences"],
            ("put back", "page") => &["reset_page"],
            // (No tool took one value of a theme away: it was removed and made anew without it.)
            ("unset", "theme") => &["save_theme", "remove_theme"],
            _ => &[],
        }
    }

    const SHIPPED_THEN: [(&str, May); 13] = [
        ("add_command_model", Person), ("list_components", Open), ("remove_theme", Asks), ("reset_page", Person), ("save_data", Asks), ("save_keys", Asks), ("save_model", Person),
        ("save_prompt", Asks), ("save_theme", Asks), ("save_ui", Asks), ("set_preferences", Open), ("share_theme", Open), ("share_ui", Open),
    ];

    /// Every old mark at every value, and every two of them: a call of today is let through as the old tool that
    /// did the same was, and no wider; what no old tool did, as it ships.
    #[test]
    fn an_old_mark_lets_nothing_through_that_its_tool_did_not_do() {
        assert_eq!(SHIPPED_THEN.map(|(old, _)| old), kinds::OLD.map(|(old, ..)| old));
        let mut calls = Vec::new();
        for kind in &kinds::EVERY {
            // (A record is known by its object; a preference that is no `set_preferences` has a mark of its own.)
            let (of, name) = match kind.name { "record" => ("projects", "x"), "preference" => ("preference", "theme"), of => (of, "x") };
            let has = |does: kinds::Does| kind.calls.contains(&does);
            use kinds::Does::{List, Read, Remove, Save, Set};
            let address = format!("{of}/{name}#key");
            let given = [
                ("list", List, "list", json!({ "kind": of })),
                ("read", Read, "read", json!({ "address": address })),
                ("save", Save, "save", json!({ "kind": of, "name": name, "text": "x" })),
                ("set", Set, "set", json!({ "address": if kind.name == "preference" { "preference/theme" } else { &address }, "value": "x" })),
                ("unset", Set, "set", json!({ "address": address })),
                ("remove", Remove, "remove", json!({ "kind": of, "name": name })),
            ];
            calls.extend(given.into_iter().filter(|(what, does, ..)| has(*does) && (*what, kind.name) != ("unset", "preference")).map(|(what, _, tool, with)| (what, kind.name, tool, with)));
        }
        calls.push(("put back", "page", "remove", json!({ "kind": "page", "name": "home" })));
        // The same by the old names themselves, which files people have still call.
        calls.extend([
            ("save", "page", "save_ui", json!({ "kind": "page", "name": "x", "text": "x" })),
            ("remove", "page", "save_ui", json!({ "kind": "page", "name": "x", "text": "" })),
            ("save", "theme", "save_theme", json!({ "name": "x" })),
            ("remove", "theme", "remove_theme", json!({ "theme": "x" })),
            ("save", "key", "save_keys", json!({ "text": "x" })),
            ("remove", "key", "save_keys", json!({ "text": "" })),
            ("save", "prompt", "save_prompt", json!({ "text": "x" })),
            ("save", "record", "save_data", json!({ "place": "projects", "values": { "title": "x" } })),
            ("remove", "record", "save_data", json!({ "place": "projects", "id": "x" })),
            ("put back", "page", "reset_page", json!({ "page": "home" })),
            ("save", "model", "add_command_model", json!({ "name": "x", "command": "ls" })),
        ]);
        let ships = Marks::default();
        for (one, _) in SHIPPED_THEN {
            for (other, _) in SHIPPED_THEN {
                for (first, words, _) in May::EVERY {
                    for (second, more, _) in May::EVERY {
                        if one == other && first != second {
                            continue;
                        }
                        let now = marks(&json!({ "marks": { one: words, other: more } }).to_string());
                        for (does, kind, tool, with) in &calls {
                            let was = as_it_was(does, kind).iter().map(|old| {
                                let shipped = SHIPPED_THEN.iter().find(|(name, _)| name == old).unwrap().1;
                                let picked = [(one, first), (other, second)].into_iter().find(|(name, _)| name == old).map(|(_, may)| may);
                                if shipped == Person { Person } else { picked.unwrap_or(shipped) }
                            }).max();
                            let judged = now.judge(tool, with).may;
                            let about = || format!("{one}: {words}, {other}: {more}; {does} {kind} by {tool}: was {was:?}, is {judged:?}");
                            match was {
                                // (To see a kind has one mark for its names and its texts: the stricter of the two there were.)
                                // (And a list has a mark of its own beside those of the page, the card and the object it is made of.)
                                Some(was) if ["list", "read"].contains(does) || *kind == "list" => assert!(judged >= was, "{}", about()),
                                Some(was) => assert_eq!(judged, was, "{}", about()),
                                None if *does == "list" => assert!(judged >= ships.judge(tool, with).may, "{}", about()),
                                None => assert_eq!(judged, ships.judge(tool, with).may, "{}", about()),
                            }
                        }
                    }
                }
            }
        }
    }

    /// Picked by an old name, by a kind's, or by the row of the page Permissions: it is the kind's that is kept.
    #[test]
    fn a_mark_picked_is_written_for_the_kind() {
        assert_eq!(["change page", "remove page", "see pet", "start_session"].map(|name| does(name, &dry_core::ui::LANGUAGES[0])), ["change pages", "remove pages", "see pets", "run start_session"]);
        let mut own = BTreeMap::from([("save-ui".to_string(), "never".to_string())]);
        // It ships asking, and an old line says otherwise: so it is written.
        mark(&mut own, "change-page", "asks").unwrap();
        assert_eq!(own.get("change page").map(String::as_str), Some("asks"));
        let read = marks(&json!({ "marks": own }).to_string());
        assert_eq!((read.of("change page"), read.of("change component")), (Asks, Person));
        let mut own = BTreeMap::new();
        mark(&mut own, "save_theme", "freely").unwrap();
        assert_eq!(own, BTreeMap::from([("change theme".to_string(), "freely".to_string())]));
        assert_eq!(marks(&json!({ "marks": own }).to_string()).of("remove theme"), Asks, "making is let run, not taking away");
        mark(&mut own, "change theme", "asks").unwrap();
        assert!(own.is_empty(), "as it ships: {own:?}");
        assert!(mark(&mut own, "save", "freely").unwrap_err().contains("change page"));
        assert!(mark(&mut own, "save_model", "freely").unwrap_err().contains("yours alone"));
    }

    /// Which mark a call is judged by, by whichever name it is called; one that hides its kind is the person's.
    #[test]
    fn a_call_is_judged_by_the_kind_of_what_it_is_for() {
        let marks = marks(r#"{ "marks": { "change page": "never", "change theme": "freely", "see pet": "asks" } }"#);
        let calls = [
            ("save", json!({ "kind": "pages", "name": "a", "text": "b" }), Person),
            ("remove", json!({ "kind": "page", "name": "a" }), Person),
            ("save_ui", json!({ "kind": "page" }), Person),
            ("confirm_ui", json!({ "kind": "page" }), Person),
            ("discard_ui", json!({ "kind": "page" }), Person),
            ("save_ui", json!({ "kind": "component" }), Asks),
            ("save", json!({ "kind": "theme" }), Open),
            ("set", json!({ "address": "theme/Sea#dark.color-accent", "value": "#112233" }), Open),
            ("set", json!({ "address": "theme/Sea#dark.color-accent" }), Asks),
            ("set", json!({ "address": "projects/dry#title" }), Asks),
            ("save_theme", json!({}), Open),
            ("read", json!({ "address": "pet/cat" }), Asks),
            ("share_ui", json!({ "kind": "pet" }), Asks),
            ("read", json!({ "address": "page/home" }), Open),
            ("list", json!({}), Open),
            ("list", json!({ "kind": "models" }), Asks),
            ("save", json!({ "kind": "model" }), Person),
            // A hole for a record or a caller to fill in, or nothing.
            ("save", json!({ "kind": "{kind}" }), Person),
            ("save", json!({ "name": "a" }), Person),
            ("set", json!({ "address": "{address}" }), Person),
            ("save_ui", json!({ "kind": "" }), Person),
        ];
        for (tool, with, may) in calls {
            assert_eq!(marks.judge(tool, &with).may, may, "{tool} {with}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_never_a_way_in() {
        let odd = marks(r#"{ "marks": { "save_theme": "often", "split_pane": { "a": "b" } } }"#);
        assert_eq!((odd.of("save_theme"), odd.of("split_pane"), odd.of("save_ui")), (Person, Person, Asks));
        // The section is no section, or the file is no file: what was made stricter is not known.
        let folder = std::env::temp_dir().join(format!("dry-marks-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let store = crate::store::Files::new(&folder);
        assert_eq!(Marks::read(&store), Marks::default(), "nothing kept yet");
        std::fs::write(folder.join("preferences.md"), "## marks\n- split_pane never\n").unwrap();
        for lost in [marks(r#"{ "marks": "freely" }"#), Marks::read(&store)] {
            assert_eq!((lost.of("split_pane"), lost.of("save_theme"), lost.of("allow_typing")), (Asks, Asks, Person), "{lost:?}");
        }
    }

    /// A file edited by hand with a slip in it: what was made stricter is not known, and it is said.
    #[test]
    fn a_slip_in_the_file_never_leaves_a_tool_open_that_the_person_closed() {
        let folder = std::env::temp_dir().join(format!("dry-marks-slip-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let store = crate::store::Files::new(&folder);
        for text in ["## Marks\n- set_preferences: never\n", "## mark\n- set_preferences: never\n", "## marks\n- set-prefernces: never\n", "## marks\n- Set preferences: never\n", "## view\n- set_preferences: never\n"] {
            std::fs::write(folder.join("preferences.md"), text).unwrap();
            let read = Marks::read(&store);
            assert_eq!((read.of("set_preferences"), read.of("save_theme"), read.of("serve")), (Asks, Asks, Person), "{text}");
            assert!(state::load(&store, &[]).notes.iter().any(|note| note.contains("not used") || note.contains("no tool by that name")), "{text}: nothing is said");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn of_two_lines_for_one_tool_the_stricter_counts() {
        for (one, other) in [("never", "freely"), ("freely", "never"), ("asks", "freely"), ("freely", "asks")] {
            let read = marks(&format!(r#"{{ "marks": {{ "set_preferences": "{one}", "set-preferences": "{other}" }} }}"#));
            assert_eq!(read.of("set_preferences"), if one == "never" || other == "never" { Person } else { Asks }, "{one}, {other}");
        }
    }

    #[test]
    fn what_the_person_picks_is_kept_only_where_it_is_other_than_shipped() {
        let kept = |name: &str, words: &str| {
            let mut own = BTreeMap::new();
            mark(&mut own, name, words).map(|()| own.into_iter().collect::<Vec<_>>())
        };
        assert_eq!(kept("change page", "never"), Ok(vec![("change page".to_string(), "never".to_string())]));
        assert_eq!((kept("change page", "Asks"), kept("split_pane", "freely")), (Ok(Vec::new()), Ok(Vec::new())));
        assert!(picked("split_pane", "sometimes").unwrap_err().contains("freely, asks, never"));
        assert!(picked("no_such_tool", "never").unwrap_err().contains("no tool by that name"));
        for (name, _) in MARKS.iter().filter(|(_, may)| *may == Person) {
            for (_, words, _) in May::EVERY {
                assert!(picked(name, words).unwrap_err().contains("yours alone"), "{name}, {words}");
            }
        }
    }
}
