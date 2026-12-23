//! The layout as it is kept: the document `workspace`, a file
//! `state/workspace.md` where state is files, a row in the database where
//! it is one. It is read at every start and every refresh, so the panes
//! come back as they were left.
//!
//! A document is sections of `- name: words` (`dry_core::Document`), so
//! the tree is written flat, each split and each pane a section of its
//! own, named by its place: panes in reading order, splits as they are
//! met going down.
//!
//! ```markdown
//! ## workspace
//! - root: split-1
//! - focus: pane-2
//!
//! ## split-1
//! - way: row
//! - holds: pane-1 55, split-2 45
//!
//! ## pane-1
//! - tabs: session:shell-1, instance:helper-1
//! - shows: session:shell-1
//!
//! ## split-2
//! - way: column
//! - holds: pane-2 60, pane-3 40
//!
//! ## pane-2
//! - tabs: session:claude-2
//! - shows: session:claude-2
//!
//! ## pane-3
//! - tabs: none
//! ```
//!
//! Why a document of its own, and not the preferences: it changes with
//! every tab shown and every divider moved, where the preferences change
//! when a person picks something, and are checked against the themes and
//! the fonts each time they are written. And why one, not one for each
//! size of screen: state is a device's own (a phone keeps its own, in its
//! own folder; a browser page its own database), so a phone never reads
//! the six panes of a Mac. What does happen is one window made narrow,
//! and that is the drawing's to answer (`boxes::laid_out` shows the
//! focused pane alone), so that the panes are all there again when the
//! window is wide again. Two documents would drift apart instead.
//!
//! Reading is lenient, as every document's is: a tab that cannot be read
//! is left out and said, a share that is no number is an equal one. A
//! file with no tree to read at all gives the stock layout, one empty
//! pane, and one note saying so; the next change writes a sound file.

use dry_core::Document;
use serde_json::{Map, Value};

use super::{Layout, Node, Pane, Split, Thing, Way};
use crate::state;
use crate::store::Store;

/// The name the document is kept as: `state/workspace.md`.
pub const NAME: &str = "workspace";

/// The section that names the root and the focus.
const TOP: &str = "workspace";

/// What a pane with no tab writes for its tabs.
const NONE: &str = "none";

/// How deep a file's splits are followed: well past `MOST_DEEP`, so a
/// file written by hand reads, and one that names itself in a ring ends.
const DEEPEST_READ: usize = 12;

/// The layout as a document: itself, and what its source held that could
/// not be used.
#[derive(Debug, Default, PartialEq)]
pub struct Written {
    pub layout: Layout,
    pub notes: Vec<String>,
}

/// The layout kept in `store`, and what could not be read of it, one line
/// each. None kept yet: the stock layout, and nothing to say.
pub fn read(store: &dyn Store) -> (Layout, Vec<String>) {
    let written: Written = state::read_or_new(store, NAME);
    (written.layout, written.notes.into_iter().map(|note| format!("{NAME}: {note}")).collect())
}

/// Keep `layout` in `store`, whole.
pub fn keep(store: &dyn Store, layout: &Layout) -> Result<(), String> {
    state::write(store, NAME, None, &Written { layout: layout.clone(), notes: Vec::new() })
}

/// A share in hundredths, as a file writes it: `55`, `33.3`.
fn share(share: f32) -> String {
    let written = format!("{:.1}", share * 100.);
    written.strip_suffix(".0").map(str::to_string).unwrap_or(written)
}

/// Write `node` as its section, and those of what it holds after it.
/// Gives the section's name.
fn write(node: &Node, sections: &mut Map<String, Value>, panes: &mut usize, splits: &mut usize) -> String {
    let pairs = |pairs: Vec<(&str, String)>| Value::Object(pairs.into_iter().map(|(name, words)| (name.to_string(), Value::String(words))).collect());
    match node {
        Node::Pane(pane) => {
            *panes += 1;
            let name = format!("pane-{panes}");
            let tabs: Vec<String> = pane.tabs.iter().map(Thing::written).collect();
            let mut values = vec![("tabs", if tabs.is_empty() { NONE.to_string() } else { tabs.join(", ") })];
            values.extend(pane.showing().map(|shown| ("shows", shown.written())));
            sections.insert(name.clone(), pairs(values));
            name
        }
        Node::Split(split) => {
            *splits += 1;
            let name = format!("split-{splits}");
            // Its own section first, so the file reads from the top down.
            sections.insert(name.clone(), Value::Null);
            let holds: Vec<String> = split.parts.iter().map(|(part, node)| format!("{} {}", write(node, sections, panes, splits), share(*part))).collect();
            sections[&name] = pairs(vec![("way", split.way.word().to_string()), ("holds", holds.join(", "))]);
            name
        }
    }
}

/// What reading a file needs as it goes down the tree.
struct Reading<'a> {
    sections: &'a Map<String, Value>,
    /// The sections read so far: one read twice would be a ring.
    used: Vec<String>,
    /// The panes' sections, in reading order: the focus is one of them.
    panes: Vec<String>,
    notes: Vec<String>,
}

impl Reading<'_> {
    /// The words under `key` in the section `name`, when there are any.
    fn words(&self, name: &str, key: &str) -> Option<&str> {
        self.sections.get(name)?.get(key)?.as_str().map(str::trim).filter(|words| !words.is_empty())
    }

    /// The node the section `name` writes; `None`, with a note, for one
    /// that is not there, was read already, or lies too deep.
    fn node(&mut self, name: &str, deep: usize) -> Option<Node> {
        if !self.sections.get(name).is_some_and(Value::is_object) {
            self.notes.push(format!("[{name}]: no such section, so it is left out"));
            return None;
        }
        if self.used.iter().any(|used| used == name) || deep > DEEPEST_READ {
            self.notes.push(format!("[{name}]: held twice, or too deep, so it is left out the second time"));
            return None;
        }
        self.used.push(name.to_string());
        let Some(holds) = self.words(name, "holds").map(str::to_string) else {
            return Some(Node::Pane(self.pane(name)));
        };
        let way = match self.words(name, "way") {
            Some("column") => Way::Column,
            Some("row") | None => Way::Row,
            Some(other) => {
                self.notes.push(format!("[{name}] way: {other}: not row or column, so it is a row"));
                Way::Row
            }
        };
        let mut parts = Vec::new();
        for held in holds.split(',').map(str::trim).filter(|held| !held.is_empty()) {
            let (inner, share) = held.split_once(' ').unwrap_or((held, ""));
            // A share that is no number is 0, which tidying makes an equal one.
            let share = share.trim().parse::<f32>().unwrap_or(0.) / 100.;
            if let Some(node) = self.node(inner.trim(), deep + 1) {
                parts.push((share, node));
            }
        }
        Some(Node::Split(Split { way, parts }))
    }

    /// The pane the section `name` writes: the tabs that read, and the
    /// one it says shows when that is one of them.
    fn pane(&mut self, name: &str) -> Pane {
        self.panes.push(name.to_string());
        let written = self.words(name, "tabs").filter(|tabs| *tabs != NONE).unwrap_or_default().to_string();
        let mut tabs = Vec::new();
        for tab in written.split(',').map(str::trim).filter(|tab| !tab.is_empty()) {
            match Thing::read(tab) {
                Ok(thing) => tabs.push(thing),
                Err(problem) => self.notes.push(format!("[{name}] tabs: {problem}; left out")),
            }
        }
        let shows = self.words(name, "shows").and_then(|shows| Thing::read(shows).ok());
        let shown = shows.and_then(|shows| tabs.iter().position(|tab| *tab == shows)).unwrap_or(0);
        Pane { tabs, shown }
    }
}

impl Document for Written {
    fn from_tree(tree: Value) -> Written {
        // Nothing kept: the stock layout, and nothing wrong.
        let sections = match tree {
            Value::Null => return Written::default(),
            Value::Object(sections) if sections.is_empty() => return Written::default(),
            Value::Object(sections) => sections,
            other => return Written { layout: Layout::default(), notes: vec![format!("not sections of a layout ({other}), so the workspace starts again as one empty pane")] },
        };
        let mut reading = Reading { sections: &sections, used: vec![TOP.to_string()], panes: Vec::new(), notes: Vec::new() };
        let root = reading.words(TOP, "root").map(str::to_string);
        let Some(root) = root.and_then(|root| reading.node(&root, 0)) else {
            let why = reading.notes.first().cloned().unwrap_or_else(|| format!("no `## {TOP}` section that names a `root`"));
            return Written { layout: Layout::default(), notes: vec![format!("the layout could not be read ({why}), so the workspace starts again as one empty pane")] };
        };
        let focus = reading.words(TOP, "focus").and_then(|focus| reading.panes.iter().position(|pane| pane == focus)).unwrap_or(0);
        let mut notes = std::mem::take(&mut reading.notes);
        notes.extend(sections.keys().filter(|name| !reading.used.contains(name)).map(|name| format!("[{name}]: not part of the layout, so not used")));
        Written { layout: Layout { root, focus }.tidied(), notes }
    }

    fn to_tree(&self) -> Value {
        let mut sections = Map::new();
        // First, though its values are known last: the file starts with it.
        sections.insert(TOP.to_string(), Value::Null);
        let root = write(&self.layout.root, &mut sections, &mut 0, &mut 0);
        let top: Map<String, Value> = [("root", root), ("focus", format!("pane-{}", self.layout.focus + 1))].into_iter().map(|(name, words)| (name.to_string(), Value::String(words))).collect();
        sections[TOP] = Value::Object(top);
        Value::Object(sections)
    }

    fn notes(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::super::moves::{self, Place, Side};
    use super::super::{said, sample};
    use super::*;
    use crate::store::Database;

    fn from_file(text: &str) -> Written {
        Written::from_file("workspace.md", text).unwrap()
    }

    #[test]
    fn a_layout_is_written_as_a_section_for_each_split_and_each_pane() {
        let layout = Layout { focus: 1, ..sample(4) };
        let file = Written { layout, notes: Vec::new() }.to_file("workspace.md").unwrap();
        let lines: Vec<&str> = file.lines().filter(|line| !line.is_empty() && !line.starts_with("<!--")).collect();
        assert_eq!(
            lines,
            [
                "## workspace",
                "- root: split-1",
                "- focus: pane-2",
                "## split-1",
                "- way: row",
                "- holds: split-2 50, split-3 50",
                "## split-2",
                "- way: column",
                "- holds: pane-1 60, pane-2 40",
                "## pane-1",
                "- tabs: session:shell-1",
                "- shows: session:shell-1",
                "## pane-2",
                "- tabs: artifact:helper-1/plan, page:settings/keys",
                "- shows: artifact:helper-1/plan",
                "## split-3",
                "- way: column",
                "- holds: pane-3 50, pane-4 50",
                "## pane-3",
                "- tabs: instance:helper-1, session:claude-2",
                "- shows: instance:helper-1",
                "## pane-4",
                "- tabs: none",
            ]
        );
    }

    #[test]
    fn every_layout_reads_back_as_it_was_written_from_a_file_and_from_a_store() {
        let moved = moves::resize(&sample(4), 13.3, Some(1)).unwrap();
        for layout in [Layout::default(), sample(1), sample(2), sample(4), Layout { focus: 3, ..sample(4) }, moved] {
            let written = Written { layout: layout.clone(), notes: Vec::new() };
            let back = from_file(&written.to_file("workspace.md").unwrap());
            assert_eq!(back.notes, Vec::<String>::new(), "{}", said(&layout));
            assert_eq!(said(&back.layout), said(&layout));
            assert_eq!(back.layout.focus, layout.focus);
            let store = Database::in_memory();
            keep(&store, &layout).unwrap();
            assert_eq!(said(&read(&store).0), said(&layout));
        }
        // Shares are kept to a tenth of a hundredth, which no eye sees.
        assert_eq!(share(1. / 3.), "33.3");
        assert_eq!(share(0.5), "50");
    }

    #[test]
    fn a_state_with_no_layout_kept_starts_with_the_stock_one_and_says_nothing() {
        assert_eq!(read(&Database::in_memory()), (Layout::default(), Vec::new()));
        assert_eq!(Written::from_tree(Value::Null), Written::default());
        assert_eq!(from_file(""), Written::default());
    }

    #[test]
    fn a_file_that_holds_no_layout_gives_the_stock_one_and_says_so_once() {
        let unreadable = from_file("## panes\n- count: 3\n");
        assert_eq!(unreadable.layout, Layout::default());
        assert_eq!(unreadable.notes, ["the layout could not be read (no `## workspace` section that names a `root`), so the workspace starts again as one empty pane"]);
        let nowhere = from_file("## workspace\n- root: split-9\n");
        assert_eq!(nowhere.layout, Layout::default());
        assert_eq!(nowhere.notes, ["the layout could not be read ([split-9]: no such section, so it is left out), so the workspace starts again as one empty pane"]);
        // Kept in a store, the note names the document, and the next change keeps a sound one.
        let store = Database::in_memory();
        store.write(NAME, None, &serde_json::json!({ "workspace": { "root": "nowhere" } }), &Value::Null).unwrap();
        let (layout, notes) = read(&store);
        assert_eq!((layout.clone(), notes.len()), (Layout::default(), 1));
        assert!(notes[0].starts_with("workspace: the layout could not be read"), "{notes:?}");
        keep(&store, &moves::open(&layout, &Thing::read("session:shell-1").unwrap(), Place::Here).unwrap()).unwrap();
        assert_eq!(read(&store), (moves::open(&layout, &Thing::read("session:shell-1").unwrap(), Place::Here).unwrap(), Vec::new()));
    }

    #[test]
    fn what_can_be_read_of_a_file_is_read_and_the_rest_is_said() {
        let text = "\
## workspace
- root: split-1
- focus: pane-b

## split-1
- way: sideways
- holds: pane-a wide, pane-b 30, pane-c, split-1 10

## pane-a
- tabs: session:shell-1, window:9, session:shell-1
- shows: session:shell-2

## pane-b
- tabs: none

## left-over
- tabs: page:home
";
        let read = from_file(text);
        // The shares that are no numbers make them all equal; the tab named twice is there once.
        assert_eq!(said(&read.layout), "row(50 [session:shell-1] | 50 *-)");
        assert_eq!(
            read.notes,
            [
                "[split-1] way: sideways: not row or column, so it is a row",
                "[pane-a] tabs: window: not a kind of thing a tab shows (session, instance, artifact, page); left out",
                "[pane-c]: no such section, so it is left out",
                "[split-1]: held twice, or too deep, so it is left out the second time",
                "[left-over]: not part of the layout, so not used",
            ]
        );
    }

    /// A file may hold more than the tools would make (written by hand):
    /// it is read as it is, and drawn as what fits.
    #[test]
    fn a_file_written_by_hand_reads_with_its_own_names_for_its_sections() {
        let text = "## workspace\n- root: all\n- focus: right\n## all\n- holds: left 2, right 1\n## left\n- tabs: session:a\n## right\n- tabs: session:b, session:c\n- shows: session:c\n";
        let read = from_file(text);
        assert_eq!(read.notes, Vec::<String>::new());
        // Shares are hundredths, but only what they are of each other counts.
        assert_eq!(said(&read.layout), "row(67 [session:a] | 33 *session:b [session:c])");
        assert_eq!(said(&moves::split(&read.layout, Side::Down).unwrap()), "row(67 [session:a] | 33 column(50 [session:c] | 50 *[session:b]))");
    }
}
