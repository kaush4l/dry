//! The workspace's tools, in the one table: what each is called with, in
//! words a person and a model read. What each does is `workspace/act.rs`;
//! the rules of a layout are `workspace/moves.rs`.
//!
//! Panes are counted from 1 in reading order (down the tree of splits,
//! each split's parts first to last), and a tab is named by what it
//! shows, written `kind:id`: `session:shell-1`, `instance:helper-1`,
//! `artifact:helper-1/plan`, `page:settings/keys`. Each tool answers with
//! what it did and the layout as it is now, in one line: every pane's
//! tabs, the shown one in brackets, the focused pane starred, inside the
//! splits with each part's share in hundredths, as in
//! `row(55 *[session:shell-1] instance:helper-1 | 45 -)`.

use super::*;
use crate::workspace::act;

/// A value a key, a page and a model each write their own way: a number
/// as a number, or as its words (a keys file gives a tool words only).
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum Said {
    Number(f64),
    Words(String),
}

impl Said {
    /// As words, either way.
    fn words(&self) -> String {
        match self {
            Said::Number(number) => number.to_string(),
            Said::Words(words) => words.clone(),
        }
    }
}

tool! {
    /// Open something in the workspace, and show the workspace: the page
    /// where several things are open side by side, in panes, each pane
    /// with tabs. It becomes a tab of the pane that has the focus, shown;
    /// or, asked `where`, of a new pane beside that one. A thing that is
    /// a tab already is never opened twice: its tab is shown where it is,
    /// and its pane gets the focus. A session whose program has ended is
    /// started again, as when its line in the list of what runs is pressed.
    fn open_in_workspace(
        store: &dyn Store,
        instances: &dyn Steered,
        /// What kind of thing: "session" (its terminal), "instance" (its
        /// run, and the box that tells it more), "artifact" (one text an
        /// instance keeps) or "page" (a page of the app).
        kind: String,
        /// Which one: a session's id ("shell-1"), an instance's
        /// ("helper-1"), an instance's id with an artifact's name
        /// ("helper-1/plan"), or a page's name ("settings/keys").
        id: String,
        /// Where it opens: "here" (a tab of the focused pane; the same as
        /// leaving it out), or "right" or "down" (a new pane beside the
        /// focused one, which is refused when there are six panes
        /// already, when splits would go more than three deep, or when
        /// the window has no room for one more).
        r#where: Option<String>,
    ) -> Result<String, String> {
        act::open(store, instances, &kind, &id, r#where.as_deref())
    }
}

tool! {
    /// Close a tab of the workspace: the one the focused pane shows, or
    /// the one named. The tab after it shows (the one before, when it
    /// was the last). A pane left with no tab is taken away, and the
    /// pane beside it gets its room; the last pane stays, empty. With no
    /// tab named, an empty focused pane is itself closed. Only the tab
    /// goes: the session or instance it showed runs on, and is still in
    /// the list of what runs.
    fn close_tab(
        store: &dyn Store,
        instances: &dyn Steered,
        /// The tab, by what it shows: "session:shell-1". Left out: the
        /// shown tab of the focused pane.
        tab: Option<String>,
    ) -> Result<String, String> {
        act::close(store, instances, tab.as_deref())
    }
}

tool! {
    /// Split the workspace's focused pane in two: a new pane at its right
    /// or under it, with half its room and the focus. When the pane has
    /// more than one tab, the new pane takes the tab beside the shown
    /// one, so the two are side by side; otherwise it is empty, and says
    /// what can be opened in it. Refused, with the reason, when there are
    /// six panes already, when splits would go more than three deep, or
    /// when the app's window has no room for one more pane of twenty
    /// letters by four lines.
    fn split_pane(
        store: &dyn Store,
        instances: &dyn Steered,
        /// Which way: "right" (side by side) or "down" (one above the other).
        way: String,
    ) -> Result<String, String> {
        act::split(store, instances, &way)
    }
}

tool! {
    /// Give the focus to another pane of the workspace: where a thing
    /// opens next, and whose terminal is typed into.
    fn focus_pane(
        store: &dyn Store,
        instances: &dyn Steered,
        /// Which pane: "next", "previous" (each goes round), or its
        /// number, 1 for the first in reading order.
        to: Said,
    ) -> Result<String, String> {
        act::focus(store, instances, &to.words())
    }
}

tool! {
    /// Show another tab of the workspace: one of the focused pane's, or
    /// a thing by its name wherever it is a tab, whose pane then gets
    /// the focus.
    fn show_tab(
        store: &dyn Store,
        instances: &dyn Steered,
        /// Which tab: "next", "previous" (each goes round the focused
        /// pane's tabs), its number in the focused pane (1 is the first),
        /// or what it shows, as in "session:shell-1".
        to: Said,
    ) -> Result<String, String> {
        act::show(store, instances, &to.words())
    }
}

tool! {
    /// Move the shown tab of the workspace's focused pane to another
    /// pane: it is the last tab there, it shows, and that pane gets the
    /// focus. The pane it leaves shows its next tab, or is taken away
    /// when it had no other.
    fn move_tab(
        store: &dyn Store,
        instances: &dyn Steered,
        /// To which pane: "next", "previous", or its number.
        to: Said,
    ) -> Result<String, String> {
        act::move_tab(store, instances, &to.words())
    }
}

tool! {
    /// Give a pane of the workspace more room, or less, by moving the
    /// divider beside it along its split. No part of a split gets
    /// smaller than a tenth of it.
    fn resize_pane(
        store: &dyn Store,
        instances: &dyn Steered,
        /// By how much, in hundredths of the split's room: 5 gives the
        /// focused pane more, -5 less.
        by: Said,
        /// A divider's number instead (1 is the first: a split's own
        /// dividers, then those inside each of its parts): it moves right
        /// or down by that much, whichever pane has the focus. The
        /// pointer's drag says this.
        divider: Option<Said>,
    ) -> Result<String, String> {
        act::resize(store, instances, &by.words(), divider.map(|divider| divider.words()).as_deref())
    }
}

tool! {
    /// Make the workspace's focused pane the only pane. Nothing is
    /// closed: the tabs of the other panes become tabs of this one,
    /// after its own.
    fn only_this_pane(
        store: &dyn Store,
        instances: &dyn Steered,
    ) -> Result<String, String> {
        act::only(store, instances)
    }
}

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use serde_json::json;

    use super::super::call;
    use crate::store::{Database, Store as _};
    use crate::workspace::boxes::{self, Measure, Rect, Seen};
    use crate::workspace::{act, moves, said, written};
    use crate::{instances::kept::Kept, state};

    /// A state with two sessions and an instance, none in the workspace
    /// yet: its layout is taken back to the stock one.
    fn prepared() -> Database {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        call(&store, "start_session", json!({ "kind": "shell" })).unwrap();
        call(&store, "start_session", json!({ "kind": "shell" })).unwrap();
        call(&store, "start_instance", json!({})).unwrap();
        written::keep(&store, &crate::workspace::Layout::default()).unwrap();
        store
    }

    fn panes(store: &Database) -> String {
        said(&act::layout(store, &Kept::new(store)))
    }

    fn page(store: &Database) -> String {
        state::read_or_new::<dry_core::Preferences>(store, state::PREFERENCES).view.page.unwrap_or_default()
    }

    #[test]
    fn a_session_started_is_a_tab_of_the_focused_pane_and_the_page_stays() {
        let store = Database::in_memory();
        call(&store, "start_session", json!({ "kind": "shell" })).unwrap();
        assert_eq!((panes(&store), page(&store)), ("*[session:shell-1]".to_string(), String::new()));
        call(&store, "split_pane", json!({ "way": "down" })).unwrap();
        call(&store, "start_session", json!({ "kind": "shell" })).unwrap();
        assert_eq!(panes(&store), "column(50 [session:shell-1] | 50 *[session:shell-2])");
    }

    #[test]
    fn opening_a_thing_shows_the_workspace_with_it_as_a_tab_and_never_twice() {
        let store = prepared();
        let open = |kind: &str, id: &str, place: Option<&str>| call(&store, "open_in_workspace", json!({ "kind": kind, "id": id, "where": place }));
        assert_eq!(open("session", "shell-1", None), Ok("session:shell-1: shown in pane 1 of 1. The workspace now: *[session:shell-1]".to_string()));
        assert_eq!(page(&store), "workspace");
        assert_eq!(open("instance", "helper-1", Some("right")), Ok("instance:helper-1: shown in pane 2 of 2. The workspace now: row(50 [session:shell-1] | 50 *[instance:helper-1])".to_string()));
        // It is also the one its own page has open.
        let view = state::read_or_new::<dry_core::Preferences>(&store, state::PREFERENCES).view;
        assert_eq!((view.session.as_deref(), view.instance.as_deref()), (Some("shell-1"), Some("helper-1")));
        // Open already: shown where it is, wherever it was asked to open.
        assert_eq!(open("session", "shell-1", Some("down")), Ok("session:shell-1: shown in pane 1 of 2. The workspace now: row(50 *[session:shell-1] | 50 [instance:helper-1])".to_string()));
        // An artifact of an instance, and a page, are tabs too.
        open("artifact", "helper-1/plan", Some("here")).unwrap();
        open("page", "settings/keys", None).unwrap();
        assert_eq!(panes(&store), "row(50 *session:shell-1 artifact:helper-1/plan [page:settings/keys] | 50 [instance:helper-1])");
    }

    #[test]
    fn what_is_not_there_to_open_is_refused_and_nothing_changes() {
        let store = prepared();
        let open = |kind: &str, id: &str, place: Option<&str>| call(&store, "open_in_workspace", json!({ "kind": kind, "id": id, "where": place })).unwrap_err();
        assert_eq!(open("session", "shell-9", None), "shell-9: no session by that id (a session's id, as in shell-1)");
        assert_eq!(open("instance", "shell-1", None), "shell-1: no instance by that id (an instance's id, as in helper-1)");
        assert_eq!(open("artifact", "helper-9/plan", None), "helper-9/plan: no artifact by that id (an instance's id, a slash and the artifact's name, as in helper-1/plan)");
        assert_eq!(open("page", "nowhere", None), "nowhere: no page by that id (a page's name, as in settings/keys)");
        assert_eq!(open("page", "workspace", None), "The workspace is where the panes are: it is not a tab of itself.");
        assert_eq!(open("window", "1", None), "window: not a kind of thing a tab shows (session, instance, artifact, page)");
        assert_eq!(open("session", "shell-1", Some("left")), "left: it opens here (a tab of the focused pane), or in a new pane at the right or down");
        assert_eq!((panes(&store), page(&store)), ("*-".to_string(), String::new()));
    }

    #[test]
    fn the_panes_are_split_focused_and_closed_by_their_tools() {
        let store = prepared();
        let does = |tool: &str, given: serde_json::Value| call(&store, tool, given);
        does("open_in_workspace", json!({ "kind": "session", "id": "shell-1" })).unwrap();
        does("open_in_workspace", json!({ "kind": "session", "id": "shell-2" })).unwrap();
        // Two tabs: the split takes the one beside the shown one.
        assert_eq!(does("split_pane", json!({ "way": "right" })), Ok("pane 2 of 2 is new, showing session:shell-1, and has the focus. The workspace now: row(50 [session:shell-2] | 50 *[session:shell-1])".to_string()));
        assert_eq!(does("split_pane", json!({ "way": "sideways" })), Err("sideways: a pane is split to the right or down".to_string()));
        // The focus by a word, by a number as a number, and as a key file writes one.
        assert_eq!(does("focus_pane", json!({ "to": "next" })), Ok("pane 1 of 2 has the focus. The workspace now: row(50 *[session:shell-2] | 50 [session:shell-1])".to_string()));
        assert!(does("focus_pane", json!({ "to": 2 })).unwrap().starts_with("pane 2 of 2 has the focus"));
        assert!(does("focus_pane", json!({ "to": "1" })).unwrap().starts_with("pane 1 of 2 has the focus"));
        assert_eq!(does("focus_pane", json!({ "to": 3 })), Err("There is no pane 3: there are 2.".to_string()));
        assert_eq!(does("focus_pane", json!({ "to": "left" })), Err("left: say which pane: next, previous, or its number (1 is the first)".to_string()));
        // The divider beside the focused pane, and one by its number.
        assert_eq!(does("resize_pane", json!({ "by": "5" })), Ok("pane 1 of 2: has more room. The workspace now: row(55 *[session:shell-2] | 45 [session:shell-1])".to_string()));
        assert_eq!(does("resize_pane", json!({ "by": -10, "divider": 1 })), Ok("divider 1: moved. The workspace now: row(45 *[session:shell-2] | 55 [session:shell-1])".to_string()));
        assert_eq!(does("resize_pane", json!({ "by": "much" })), Err("much: say by how much, as a number of hundredths of the split: 5 gives more, -5 less".to_string()));
        assert_eq!(does("resize_pane", json!({ "by": 5, "divider": 4 })), Err("There is no divider 4: there is 1.".to_string()));
        // A tab moved to the other pane; then that pane closed tab by tab.
        assert_eq!(does("move_tab", json!({ "to": "next" })), Ok("session:shell-2: moved to pane 1 of 1. The workspace now: *session:shell-1 [session:shell-2]".to_string()));
        assert_eq!(does("show_tab", json!({ "to": "previous" })), Ok("pane 1 of 1 shows session:shell-1. The workspace now: *[session:shell-1] session:shell-2".to_string()));
        assert_eq!(does("show_tab", json!({ "to": "session:shell-2" })), Ok("pane 1 of 1 shows session:shell-2. The workspace now: *session:shell-1 [session:shell-2]".to_string()));
        assert_eq!(does("show_tab", json!({ "to": 3 })), Err("There is no tab 3 in this pane: it has 2.".to_string()));
        assert_eq!(does("close_tab", json!({ "tab": "session:shell-1" })), Ok("session:shell-1: closed. The workspace now: *[session:shell-2]".to_string()));
        assert_eq!(does("close_tab", json!({})), Ok("session:shell-2: closed. The workspace now: *-".to_string()));
        assert_eq!(does("close_tab", json!({})), Err("Nothing is open here to close.".to_string()));
        assert_eq!(does("only_this_pane", json!({})), Err("This is the only pane.".to_string()));
        // Closed, the sessions run on: only their tabs went.
        assert_eq!(state::load(&store, &[]).data.records("sessions").len(), 2);
    }

    #[test]
    fn closing_the_last_tab_of_a_pane_says_that_the_pane_went_with_it() {
        let store = prepared();
        call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-1" })).unwrap();
        call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-2", "where": "down" })).unwrap();
        assert_eq!(call(&store, "close_tab", json!({})), Ok("session:shell-2: closed, and its pane with it. The workspace now: *[session:shell-1]".to_string()));
        call(&store, "split_pane", json!({ "way": "right" })).unwrap();
        assert_eq!(call(&store, "close_tab", json!({})), Ok("the empty pane: closed, and its pane with it. The workspace now: *[session:shell-1]".to_string()));
    }

    #[test]
    fn a_thing_that_is_removed_drops_out_of_the_workspace_when_it_is_next_read() {
        let store = prepared();
        call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-1" })).unwrap();
        call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-2", "where": "right" })).unwrap();
        call(&store, "open_in_workspace", json!({ "kind": "artifact", "id": "helper-1/plan" })).unwrap();
        assert_eq!(panes(&store), "row(50 [session:shell-1] | 50 *session:shell-2 [artifact:helper-1/plan])");
        call(&store, "remove_session", json!({ "id": "shell-1" })).unwrap();
        // The document still names it; what is read does not, and its pane went.
        assert!(said(&written::read(&store).0).contains("session:shell-1"));
        assert_eq!(panes(&store), "*session:shell-2 [artifact:helper-1/plan]");
        let shown = state::load(&store, &[]);
        let tabs: Vec<&str> = shown.data.records("pane-tabs").iter().map(|tab| tab.id.as_str()).collect();
        assert_eq!(tabs, ["session:shell-2", "artifact:helper-1/plan"]);
        assert_eq!(shown.workspace.layout.count(), 1);
        // The next change keeps it as read.
        call(&store, "show_tab", json!({ "to": "next" })).unwrap();
        assert_eq!(said(&written::read(&store).0), "*[session:shell-2] artifact:helper-1/plan");
    }

    #[test]
    fn the_layout_is_kept_and_a_new_start_shows_it_again() {
        let store = prepared();
        call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-1" })).unwrap();
        call(&store, "open_in_workspace", json!({ "kind": "instance", "id": "helper-1", "where": "right" })).unwrap();
        call(&store, "resize_pane", json!({ "by": 12 })).unwrap();
        // Read as a start reads it, from the store alone.
        let again = state::load(&store, &[]);
        assert_eq!(said(&again.workspace.layout), "row(38 [session:shell-1] | 62 *[instance:helper-1])");
        // The pane that shows the instance has its run's records; the terminal needs none.
        let held: Vec<String> = again.workspace.held.iter().map(|(thing, records)| format!("{} {}", thing.written(), records.len())).collect();
        assert_eq!(held, ["instance:helper-1 5"]);
        let panes: Vec<String> = again.data.records("panes").iter().map(|pane| format!("{} {} {}", pane.id, pane.words("shows"), pane.words("focused"))).collect();
        assert_eq!(panes, ["1 shell 1 ", "2 helper 1 yes"]);
        // A document that cannot be read: the stock layout, said once among the notes.
        store.write(written::NAME, None, &json!({ "panes": { "count": "3" } }), &serde_json::Value::Null).unwrap();
        let broken = state::load(&store, &[]);
        assert_eq!(said(&broken.workspace.layout), "*-");
        assert_eq!(broken.notes.iter().filter(|note| note.starts_with("workspace: the layout could not be read")).count(), 1, "{:?}", broken.notes);
    }

    /// Every press a pane offers, with tabs in two panes and one pane
    /// empty: each tab's name and its close button, each pane's mark, and
    /// each kind an empty pane offers to start. Each is called, on a state
    /// of its own, as the components give it, and none is refused.
    #[test]
    fn every_press_a_pane_offers_is_one_its_tool_takes() {
        let with_panes = || {
            let store = prepared();
            call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-1" })).unwrap();
            call(&store, "open_in_workspace", json!({ "kind": "instance", "id": "helper-1" })).unwrap();
            call(&store, "open_in_workspace", json!({ "kind": "session", "id": "shell-2", "where": "right" })).unwrap();
            call(&store, "split_pane", json!({ "way": "down" })).unwrap();
            store
        };
        let store = with_panes();
        assert_eq!(panes(&store), "row(50 session:shell-1 [instance:helper-1] | 50 column(50 [session:shell-2] | 50 *-))");
        let loaded = state::load(&store, &[]);
        // (What an instance's own components call in a pane is what they
        // call on its page, which the test of every page's presses covers.)
        let own = ["show_tab", "close_tab", "focus_pane", "start_session"];
        let presses: Vec<(String, dry_core::ui::Call)> = loaded.ui.presses(&loaded.data).into_iter().filter(|(id, made)| id.starts_with("panes/") && own.contains(&&*made.tool)).collect();
        let tools: Vec<&str> = presses.iter().map(|(_, made)| &*made.tool).collect();
        // Three tabs, each shown and closed; three panes, each a mark.
        assert_eq!((tools.iter().filter(|tool| **tool == "show_tab").count(), tools.iter().filter(|tool| **tool == "close_tab").count(), tools.iter().filter(|tool| **tool == "focus_pane").count()), (3, 3, 3));
        assert!(tools.contains(&"start_session"), "{tools:?}");
        for (id, made) in presses {
            let store = with_panes();
            let given: serde_json::Value = made.with.iter().map(|(name, given)| (name.to_string(), match given { dry_core::ui::Given::Words(words) => json!(&**words), _ => json!(null) })).collect();
            let said = call(&store, &made.tool, given);
            assert!(said.is_ok(), "{id}: {said:?}");
        }
    }

    /// One more pane is refused where the window has no room for it; with
    /// no window nothing is known of its room, and only the limits hold.
    #[test]
    fn a_split_is_refused_where_the_window_last_said_it_has_no_room() {
        let measure = Measure { cell: (8., 16.), strip: 30., gap: 8., inset: 8., marks: 30. };
        let seen = |w: f32, h: f32| Seen { room: Rect { x: 0., y: 0., w, h }, measure, folded: false };
        let one = crate::workspace::Layout::default();
        let two = moves::split(&one, moves::Side::Right).unwrap();
        assert_eq!(boxes::too_small(&two, Some(&seen(800., 400.))), None);
        assert!(boxes::too_small(&two, Some(&seen(300., 400.))).unwrap().starts_with("There is no room for another pane here: each needs 20 letters by 4 lines"));
        // Six panes, whatever the room: the limit's own sentence.
        let store = Database::in_memory();
        for _ in 0..5 {
            call(&store, "split_pane", json!({ "way": "right" })).unwrap();
        }
        assert_eq!(call(&store, "split_pane", json!({ "way": "right" })), Err("There are 6 panes already, the most there can be: close one first.".to_string()));
        assert_eq!(act::layout(&store, &Kept::new(&store)).count(), 6);
    }
}
