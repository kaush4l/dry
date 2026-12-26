//! A browser test that draws: the app is started in the test's own page,
//! as `start` starts it, and every page of `ui/pages/` is drawn once by the
//! real drawing code. A page that cannot be drawn in a browser fails here.
//!
//! ```text
//!   the test ──► the_app: run(a new, empty state) ──► GPUI sets up the GPU ──► the window opens
//!            ──► for each page: set_preferences { page } ──► reload ──► window.draw
//!                                                                         │
//!                               a panic in the drawing is the test's own ◄┘
//! ```
//!
//! Why it is here. The desktop's `dry --check` draws every page too, but a
//! browser differs where it matters: it has no fonts but the two the app
//! carries, so a family asked for by any other name ends the page (GPUI
//! finds no font to fall back on, and panics). That shipped once, on the
//! gallery page, and no test saw it: every other browser test runs code,
//! and none drew.
//!
//! The drawing is done inside the test (`window.draw`), not left to the
//! browser's next frame: a panic in a frame's callback is only a line in
//! the console, and no test would fail for it.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{AnyWindowHandle, AsyncApp};
use serde_json::json;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::js_sys::{Promise, Reflect};
use wasm_bindgen_test::wasm_bindgen_test;

use super::{change, fresh};
use crate::{StateSource, run, state, view};

/// How long the browser is given to set up its graphics and open the
/// window, in steps of 50 ms: 30 seconds.
const STEPS: usize = 600;

/// Wait this many milliseconds, letting the page's own work go on.
async fn wait(milliseconds: i32) {
    let waited = Promise::new(&mut |done, _| {
        web_sys::window().expect("a page").set_timeout_with_callback_and_timeout_and_arguments_0(&done, milliseconds).expect("a timer");
    });
    let _ = JsFuture::from(waited).await;
}

/// Look every 50 ms until `found` gives something, for at most 30 seconds.
async fn until<T>(mut found: impl FnMut() -> Option<T>) -> Option<T> {
    for _ in 0..STEPS {
        if let Some(found) = found() {
            return Some(found);
        }
        wait(50).await;
    }
    None
}

/// Give the test's page the height the app's own page has (`index.html`):
/// GPUI's canvas fills the body, and a body with no height has none to fill.
fn fill_the_page() {
    let document = web_sys::window().and_then(|window| window.document()).expect("a page");
    for part in ["documentElement", "body"] {
        let style = Reflect::get(&document, &part.into()).and_then(|part| Reflect::get(&part, &"style".into())).expect("the page's style");
        Reflect::set(&style, &"height".into(), &"100%".into()).expect("a height");
        Reflect::set(&style, &"margin".into(), &"0".into()).expect("a margin");
    }
}

thread_local! {
    /// The app the tests started, and its window: there is one a page.
    static STARTED: RefCell<Option<(AsyncApp, AnyWindowHandle)>> = const { RefCell::new(None) };
}

/// The app, started in the test's own page as `start` starts it, on a
/// state of its own that is kept nowhere; and its window. Started by the
/// first test that asks, and the same one for every test after: a page
/// runs one app. Nothing is begun in it (no instance's step, no session's
/// terminal) unless a test does.
pub(super) async fn the_app() -> (AsyncApp, AnyWindowHandle) {
    if let Some(started) = STARTED.with(|started| started.borrow().clone()) {
        return started;
    }
    fill_the_page();
    let started: Rc<RefCell<Option<AsyncApp>>> = Rc::default();
    let ready = started.clone();
    run(StateSource::Kept(Rc::new(fresh())), None, move |cx| *ready.borrow_mut() = Some(cx.to_async()));
    let app = until(|| started.borrow().clone()).await;
    let app = app.expect("the app never started: the browser gave GPUI no graphics (WebGPU or WebGL 2) within 30 seconds");
    let window: Option<AnyWindowHandle> = until(|| app.update(|cx| cx.windows().first().copied())).await;
    let window = window.expect("the window never opened");
    // Started with no page asked for, as a browser with no `?page=` in its
    // address starts it: the app opens on the dashboard.
    let opened = app.update(|cx| cx.global::<view::CurrentSource>().0.name.to_string());
    assert_eq!(opened, crate::pages::OPENING, "the app opens on the dashboard");
    STARTED.with(|started| *started.borrow_mut() = Some((app.clone(), window)));
    (app, window)
}

#[wasm_bindgen_test]
async fn every_page_is_drawn_in_a_browser() {
    let (app, window) = the_app().await;

    let pages: Vec<String> = app.update(|cx| {
        let StateSource::Kept(store) = cx.global::<StateSource>();
        state::ui(store.as_ref(), &mut Vec::new()).pages().iter().map(|page| page.name.to_string()).collect()
    });
    assert!(pages.len() >= 7, "{pages:?}");
    // The server page in its browser form: a session in the page, open,
    // with a screen the shell wrote on, and its kernel listed. (Nothing
    // was begun, so no kernel is started: the screen and the kernel are
    // put there by hand.)
    let session = app.update(|cx| {
        let (started, _) = change(cx, "start_session", json!({ "kind": "shell" })).expect("a page starts a shell session");
        started.split(':').next().unwrap_or_default().to_string()
    });
    crate::terminals::open(&session, 80, 24);
    crate::terminals::feed(&session, b"~ $ uname -sm\r\nLinux wasm64\r\n~ $ ");
    super::kernels::keep(vec![crate::sessions::kernels::Kernel { id: session.clone(), used: Some(41), limit: Some(2048), ..Default::default() }]);
    // Its shell rings the bell: that waits for the person until the
    // session's terminal is drawn, which only the server page does.
    crate::terminals::feed(&session, b"\x07");
    let mut looked_at = false;
    for page in &pages {
        web_sys::console::log_1(&JsValue::from_str(&format!("drawing {page}")));
        app.update(|cx| {
            change(cx, "set_preferences", json!({ "page": page })).unwrap_or_else(|problem| panic!("{page}: not shown: {problem}"));
            // Drawn here, so a panic in the drawing fails this test.
            let drawn = window.update(cx, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            drawn.unwrap_or_else(|problem| panic!("{page}: not drawn: {problem}"));
            // And it was this page that was drawn, not the one before.
            assert_eq!(&*cx.global::<view::CurrentSource>().0.name, page.as_str());
            // On every page the frame lists what runs: the one session.
            the_frame_lists_the_session(cx, &session, page);
            // Drawing the open session's terminal is looking at it: on its
            // own page, and in the workspace, where it is a tab.
            looked_at |= page == "server" || page == "workspace";
            assert_eq!(crate::terminals::rang(&session), !looked_at, "{page}: the bell waits until the session's terminal is drawn, and not after");
            if page == "server" {
                the_sessions_page_is_a_browsers(cx, &session);
            }
            if page == "dashboard" {
                the_dashboard_shows_how_everything_stands(cx, &session);
            }
            if page == "home" {
                the_home_page_is_its_engines(cx);
            }
        });
    }
    // As it was found, for the tests after.
    app.update(|cx| change(cx, "remove_session", json!({ "id": session })).map(|_| ())).expect("the session is removed");
    crate::terminals::close(&session);
    super::kernels::keep(Vec::new());
}

/// The page follows the room the browser gives it: a window made narrow, a
/// phone turned sideways and back. (The page's own height and width stand for the
/// browser's window: GPUI looks at its canvas, which fills the body.)
#[wasm_bindgen_test]
async fn the_page_is_as_large_as_the_browser_makes_it() {
    let (app, window) = the_app().await;
    let body = web_sys::window().and_then(|window| window.document()).and_then(|document| document.body()).expect("a page");
    let style = Reflect::get(&body, &"style".into()).expect("the page's style");
    let drawn = || {
        app.update(|cx| {
            let viewport = window.update(cx, |_, window, _| window.viewport_size()).expect("the window is open");
            (f32::from(viewport.width).round(), f32::from(viewport.height).round())
        })
    };
    let before = drawn();
    for (across, down) in [(844., 390.), (390., 844.)] {
        for (side, length) in [("width", across), ("height", down)] {
            Reflect::set(&style, &side.into(), &format!("{length}px").into()).expect("a size");
        }
        let follows = until(|| (drawn() == (across, down)).then_some(())).await;
        assert!(follows.is_some(), "the page is {:?}, where the browser gives it {across} by {down}", drawn());
    }
    Reflect::set(&style, &"width".into(), &"".into()).expect("a size");
    Reflect::set(&style, &"height".into(), &"100%".into()).expect("a size");
    assert!(until(|| (drawn() == before).then_some(())).await.is_some(), "as it was found");
}

/// The command palette, by the keyboard, in a browser: its chord opens
/// it, letters typed go into its box and filter its lines, Enter runs the
/// first, and the page shown is the one that line names. Each key goes
/// through the window as a pressed key does (`dispatch_keystroke`), so the
/// listener in `keys.rs` hears it first, as it does a real one.
///
/// ```text
///   cmd-k (ctrl-k off a Mac) ─► keys.rs: bound ─► press(open_palette) ─► the palette opens
///   s, e, r, v ─► not bound, not the palette's ─► the box that has the keyboard: typed
///   enter ─► the palette's ─► press(set_preferences { page: server }) ─► the page changes
/// ```
///
/// A chord that is bound to nothing is not taken: the window says it did
/// nothing with it, which is what lets a browser keep its own shortcuts.
#[wasm_bindgen_test]
async fn the_palette_opens_by_its_chord_takes_what_is_typed_and_enter_opens_the_page() {
    use crate::palette::overlay;
    use gpui::Keystroke;

    let (app, window) = the_app().await;
    let held = if crate::keys::on_a_mac() { "cmd" } else { "ctrl" };
    // A key pressed in the window. True when something took it.
    let press = |keys: String| {
        app.update(|cx| {
            let keystroke = Keystroke::parse(Box::leak(keys.into_boxed_str())).expect("a key the toolkit knows");
            window.update(cx, |_, window, cx| window.dispatch_keystroke(keystroke, cx)).expect("the window is open")
        })
    };
    let draw = || {
        app.update(|cx| {
            let drawn = window.update(cx, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            drawn.expect("the window is drawn");
        })
    };
    let shown = || app.update(|cx| cx.global::<view::CurrentSource>().0.name.to_string());
    let open = || app.update(|cx| overlay::open_one(cx).is_some());
    app.update(|cx| {
        // A press is a call in the page's line of calls (`web::press`): the
        // tests' app has none until one is asked for.
        if !cx.has_global::<super::Calls>() {
            cx.set_global(super::Calls { keep: false, last: Promise::resolve(&JsValue::UNDEFINED) });
        }
        change(cx, "set_preferences", json!({ "page": "home" })).expect("home is a page");
    });
    draw();
    assert_eq!((shown(), open()), ("home".to_string(), false));

    // Bound to nothing: not taken, so a browser does with it what it does.
    assert!(!press(format!("{held}-e")), "a chord that is not bound is left alone");
    assert!(!open());
    // Its chord: taken, and the palette is open with the keyboard in its box.
    assert!(press(format!("{held}-k")), "the palette's chord is the app's");
    assert!(open(), "the palette opens by its chord");
    draw();
    // Every line is there while nothing is typed; the pages come first.
    let all = app.update(|cx| overlay::open_one(cx).expect("open").read(cx).names(cx));
    assert!(all.len() > 12 && all[0] == "Dashboard" && all[1] == "Home", "{all:?}");

    for letter in ["s", "e", "r", "v"] {
        assert!(press(letter.to_string()), "{letter}: typed into the palette's box");
    }
    let (typed, lines) = app.update(|cx| {
        let palette = overlay::open_one(cx).expect("open");
        (palette.read(cx).typed(cx), palette.read(cx).names(cx))
    });
    assert_eq!(typed, "serv");
    assert_eq!(lines.first().map(String::as_str), Some("Server"), "{lines:?}");
    assert!(lines.len() < all.len(), "what is typed filters the lines");
    draw();

    // Enter runs the first line: the palette closes, and the page is the server page.
    assert!(press("enter".to_string()));
    let changed = until(|| (shown() == "server").then_some(())).await;
    assert!(changed.is_some(), "Enter on the line Server opens that page; it shows {}", shown());
    assert!(!open(), "running a line closes the palette");
    draw();

    // Open again, Escape closes it and nothing is run.
    assert!(press(format!("{held}-k")));
    assert!(open());
    assert!(press("escape".to_string()));
    assert!(!open() && shown() == "server");
    // Open again, a press beside it closes it, and nothing is run.
    assert!(press(format!("{held}-k")));
    draw();
    app.update(|cx| {
        let corner = gpui::point(gpui::px(2.), gpui::px(2.));
        let down = gpui::MouseDownEvent { button: gpui::MouseButton::Left, position: corner, modifiers: Default::default(), click_count: 1, first_mouse: false };
        window.update(cx, |_, window, cx| window.dispatch_event(gpui::PlatformInput::MouseDown(down), cx)).expect("the window is open");
    });
    assert!(!open() && shown() == "server", "a press beside the palette closes it");
    // Closed, its keys are nobody's again.
    assert!(!press("escape".to_string()), "Escape is not taken while the palette is closed");

    // As it was found, for the tests after.
    app.update(|cx| change(cx, "set_preferences", json!({ "page": "home" })).map(|_| ())).expect("home is a page");
}

/// Two sessions side by side in the workspace, in a browser: each pane's
/// terminal is told the letters that fit its own pane, what is typed
/// goes to the terminal of the pane that has the focus and to no other,
/// and closing a pane's last tab takes the pane away.
///
/// ```text
///   start_session x2 ─► both are tabs of the one pane
///   split_pane right ─► the new pane takes the tab beside the shown one: two panes, one session each
///   draw ─► each terminal paints in its pane ─► terminals::wanted is that pane's letters and lines
///   l, s, enter ─► the focused pane's terminal ─► its program's bytes; the other's has none
///   focus_pane previous, x ─► the other terminal now
///   close_tab ─► its pane goes: one pane, as wide as the room
/// ```
///
/// The window is taken to be a desktop's size while it is drawn (as
/// `dry --check` does), whatever the test page's own is. No kernel is
/// started: the two screens are opened by hand, as the test above does.
#[wasm_bindgen_test]
async fn two_sessions_side_by_side_each_have_their_panes_size_and_only_the_focused_one_is_typed_into() {
    use crate::workspace::boxes::{self, Shown};
    use crate::workspace::{Layout, act, said, written};
    use gpui::Keystroke;

    let (app, window) = the_app().await;
    let draw = || {
        app.update(|cx| {
            cx.set_global(view::Probe::of(1280., 860.));
            let drawn = window.update(cx, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            drawn.expect("the window is drawn");
            cx.remove_global::<view::Probe>()
        })
    };
    let press = |keys: &'static str| app.update(|cx| window.update(cx, |_, window, cx| window.dispatch_keystroke(Keystroke::parse(keys).expect("a key the toolkit knows"), cx)).expect("the window is open"));
    let does = |tool: &'static str, given: serde_json::Value| app.update(|cx| change(cx, tool, given).map(|(said, _)| said));
    let layout = || {
        app.update(|cx| {
            let StateSource::Kept(store) = cx.global::<StateSource>();
            said(&act::layout(store.as_ref(), &crate::instances::kept::Kept::new(store.as_ref())))
        })
    };
    // The panes the last drawing put where, left edge and width, from what it measured.
    let panes = |probe: &view::Probe| -> Vec<(f32, f32)> { probe.boxes.iter().filter(|(id, _)| id.starts_with("workspace/") && id.ends_with("(pane)")).map(|(_, bounds)| (f32::from(bounds.left()), f32::from(bounds.size.width))).collect() };

    app.update(|cx| {
        if !cx.has_global::<super::Calls>() {
            cx.set_global(super::Calls { keep: false, last: Promise::resolve(&JsValue::UNDEFINED) });
        }
        // Whatever a test before left in the workspace: one empty pane.
        let StateSource::Kept(store) = cx.global::<StateSource>();
        written::keep(store.as_ref(), &Layout::default()).expect("the layout is kept");
    });
    let started = |said: String| said.split(':').next().unwrap_or_default().to_string();
    let first = started(does("start_session", json!({ "kind": "shell" })).expect("a page starts a shell session"));
    // (A page starts one only; a second one is kept from before that was so.)
    let second = app.update(|cx| {
        let StateSource::Kept(store) = cx.global::<StateSource>();
        crate::sessions::one_from_before(store.as_ref())
    });
    does("open_in_workspace", json!({ "kind": "session", "id": second })).expect("the second is a tab too");
    for session in [&first, &second] {
        crate::terminals::open(session, 80, 24);
        crate::terminals::feed(session, b"~ $ ");
    }
    assert_eq!(layout(), format!("*session:{first} [session:{second}]"), "each session started is a tab of the focused pane");
    does("open_in_workspace", json!({ "kind": "session", "id": first })).expect("the first is shown in the workspace");
    assert_eq!(app.update(|cx| cx.global::<view::CurrentSource>().0.name.to_string()), "workspace");
    does("split_pane", json!({ "way": "right" })).expect("the pane is split");
    assert_eq!(layout(), format!("row(50 [session:{first}] | 50 *[session:{second}])"));

    // Drawn twice: the first gives the keyboard to the focused pane's
    // terminal once it is done, the second paints with it there.
    draw();
    let probe = draw();
    let seen = boxes::seen().expect("the workspace said what room it was given");
    let read = app.update(|cx| cx.global::<crate::workspace::drawn::CurrentWorkspace>().0.clone());
    let Shown::Split { panes: boxed, dividers } = boxes::laid_out(&read.layout, seen.room, &seen.measure, seen.folded) else { panic!("two panes fit a desktop's window side by side: {seen:?}") };
    assert_eq!((boxed.len(), dividers.len(), panes(&probe).len()), (2, 1, 2));
    let drawn_panes = panes(&probe);
    assert!(drawn_panes[0].0 + drawn_panes[0].1 <= drawn_panes[1].0, "side by side: {drawn_panes:?}");
    for (pane, session) in [(&boxed[0], &first), (&boxed[1], &second)] {
        let wanted = crate::terminals::wanted(session).expect("its screen is open");
        // Its program is told the letters that fit its own pane, which is no longer the 80 by 24 it opened with.
        assert_eq!(wanted, boxes::terminal(pane.content, &seen.measure), "{session}");
        assert!(wanted != (80, 24) && wanted.0 >= boxes::LEAST_COLUMNS && wanted.1 >= boxes::LEAST_LINES, "{session}: {wanted:?}");
        assert!(wanted.0 as f32 * seen.measure.cell.0 <= pane.content.w && wanted.1 as f32 * seen.measure.cell.1 <= pane.content.h, "{session}: {wanted:?} in {:?}", pane.content);
    }
    // The left pane is the narrower by the divider's gap at most: both halves of the room.
    assert!((drawn_panes[0].1 - drawn_panes[1].1).abs() <= 1., "{drawn_panes:?}");

    // What is typed goes to the terminal of the pane with the focus: the second.
    let waiting = |session: &str| String::from_utf8_lossy(&crate::terminals::take_waiting(session)).to_string();
    (waiting(&first), waiting(&second));
    for key in ["l", "s", "enter"] {
        press(key);
    }
    assert_eq!((waiting(&first), waiting(&second)), (String::new(), "ls\r".to_string()), "only the focused pane's terminal is typed into");
    // The focus moved by its tool: now the first is typed into, and the second is not.
    does("focus_pane", json!({ "to": "previous" })).expect("the other pane gets the focus");
    draw();
    draw();
    press("x");
    press("enter");
    assert_eq!((waiting(&first), waiting(&second)), ("x\r".to_string(), String::new()));

    // Closing the focused pane's only tab takes the pane away: one pane, with the room.
    let closed = does("close_tab", json!({})).expect("the tab is closed");
    assert!(closed.starts_with(&format!("session:{first}: closed, and its pane with it")), "{closed}");
    assert_eq!(layout(), format!("*[session:{second}]"));
    let probe = draw();
    let left = panes(&probe);
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].1 > drawn_panes[0].1 + drawn_panes[1].1, "the pane left has the whole room: {left:?} after {drawn_panes:?}");
    draw();
    let alone = boxes::laid_out(&Layout::default(), seen.room, &seen.measure, seen.folded).panes()[0];
    assert_eq!(crate::terminals::wanted(&second), Some(boxes::terminal(alone.content, &seen.measure)), "and its terminal is told its new size");

    // As it was found, for the tests after.
    for session in [&first, &second] {
        does("remove_session", json!({ "id": session })).expect("the session is removed");
        crate::terminals::close(session);
    }
    does("set_preferences", json!({ "page": "home" })).expect("home is a page");
    assert_eq!(layout(), "*-");
}

/// What the frame just drew beside the page, whichever page it is: the
/// list of what runs, here the one session, in a page's own words. It is
/// being started, so it works and nothing needs the person; its line is
/// marked as the open one on the server page, and on the workspace's,
/// where it is the tab the focused pane shows, and on no other.
fn the_frame_lists_the_session(cx: &gpui::App, session: &str, page: &str) {
    use dry_core::ui::Element;

    let running = cx.global::<crate::frame::CurrentRunning>();
    assert_eq!(running.lines.len(), 1, "{page}");
    let Element::StatusLine { name, about, state, open, call, .. } = &running.lines[0].element else { panic!("{page}: {:?}", running.lines[0]) };
    assert_eq!((&**name, about.as_deref(), &**state), (session.replace("shell-", "instance ").as_str(), Some("Starting its Linux machine"), "working"), "{page}");
    assert_eq!(open.is_some(), page == "server" || page == "workspace", "{page}");
    let call = call.as_ref().expect("a press opens it");
    assert_eq!((&*call.tool, call.with.len()), ("open_running", 1), "{page}");
    // The record it was made from says where it runs: in this page.
    let StateSource::Kept(store) = cx.global::<StateSource>();
    let loaded = state::load(store.as_ref(), &[]);
    let listed: Vec<(String, String, String)> = loaded.data.records("running").iter().map(|one| (one.id.clone(), one.words("what").to_string(), one.words("where").to_string())).collect();
    assert_eq!(listed, [(session.to_string(), "shell".to_string(), "In this page".to_string())], "{page}");
}

/// Every tile and every "nothing here" on the page just drawn, as it was
/// filled: a tile's name and the line under it; the words of an `empty`.
fn tiles_and_empties(cx: &gpui::App) -> (Vec<(String, String)>, Vec<String>) {
    use dry_core::ui::{Element, Node};
    fn found(nodes: &[Node], tiles: &mut Vec<(String, String)>, empty: &mut Vec<String>) {
        for node in nodes {
            match &node.element {
                Element::Tile { name, about, .. } => tiles.push((name.to_string(), about.as_deref().unwrap_or_default().to_string())),
                Element::Empty { title, .. } => empty.push(title.to_string()),
                Element::Grid { holds } | Element::Row { holds } | Element::Card { holds, .. } | Element::Collapsible { holds, .. } => found(holds, tiles, empty),
                Element::Columns { holds } => holds.iter().for_each(|part| found(&part.holds, tiles, empty)),
                _ => {}
            }
        }
    }
    let (mut tiles, mut empty) = (Vec::new(), Vec::new());
    found(&cx.global::<view::CurrentSkeleton>().0.nodes, &mut tiles, &mut empty);
    (tiles, empty)
}

/// What the dashboard just drawn says, in a browser page with one shell
/// session being started, whose Linux machine uses 41 MB of 2048: the
/// three figures, the instance, the app's own tiles; and, with nothing that
/// needs the person and no engine started, words that say so. (Its bell rang, but
/// a session still being started waits for nobody: `running.rs`.)
fn the_dashboard_shows_how_everything_stands(cx: &gpui::App, session: &str) {
    let name = session.replace("shell-", "instance ");
    let (tiles, empty) = tiles_and_empties(cx);
    let tile = |name: &str, says: &str| (name.to_string(), says.to_string());
    for expected in [
        tile("0", "need you"),
        tile("1", "runs"),
        tile("41 MB", "of 2048 MB, in 1 Linux machine"),
        tile(&name, "Starting its Linux machine · In this page"),
        tile("Theme", "Default, light"),
    ] {
        assert!(tiles.contains(&expected), "{expected:?}: {tiles:?}");
    }
    assert_eq!(empty, ["Nothing that runs needs you", "No run yet"]);
    // A press on the session's tile opens it, and one of the app's its page.
    let StateSource::Kept(store) = cx.global::<StateSource>();
    let loaded = state::load(store.as_ref(), &[]);
    let leads: Vec<String> = loaded.ui.presses(&loaded.data).into_iter().filter(|(id, call)| id.starts_with("dashboard/") && &*call.tool == "go_to").map(|(_, call)| format!("{:?}", call.with)).collect();
    for to in [format!("session:{session}"), "page:settings".to_string()] {
        assert!(leads.iter().any(|with| with.contains(&to)), "{to}: {leads:?}");
    }
    assert!(!crate::models::think::in_force(cx).is_connected(), "no model is kept in a new page, so the home page asks for one");
}

/// What the home page just drawn is: one engine's page. The engine it
/// shows by its name, behind "more" a tile for each engine the app carries (a press on
/// which shows that one), the box that starts a run with its first words,
/// and, with no run yet, words that say so; and a page list that does not
/// lead to the gallery.
fn the_home_page_is_its_engines(cx: &gpui::App) {
    let StateSource::Kept(store) = cx.global::<StateSource>();
    let loaded = state::load(store.as_ref(), &[]);
    let ids = |object: &str| loaded.data.records(object).iter().map(|record| record.id.clone()).collect::<Vec<String>>();
    assert_eq!(ids("engine-tiles"), ["helper", "builder", "designer", "coder"]);
    assert_eq!(&*loaded.data.records("home-engine")[0].words("name"), "helper");
    // The one whose program has its own tools needs a computer: a page paired with none says so, and starts nothing.
    let refused = crate::tools::call(store.as_ref(), "start_run", serde_json::json!({ "words": "Hi", "engine": "coder" })).unwrap_err();
    assert!(refused.contains("only on a computer, and this is a browser page"), "{refused}");
    let (tiles, empty) = tiles_and_empties(cx);
    assert_eq!(tiles.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["helper", "builder", "designer", "coder"]);
    assert_eq!(empty, ["No run yet", "Nothing was changed yet", "No run is open", "No artifact yet"]);
    let presses = loaded.ui.presses(&loaded.data);
    let leads: Vec<String> = presses.iter().filter(|(id, call)| id.starts_with("home/") && &*call.tool == "go_to").map(|(_, call)| format!("{:?}", call.with)).collect();
    for engine in ["helper", "builder", "designer", "coder"] {
        assert!(leads.iter().any(|with| with.contains(&format!("engine:{engine}"))), "{engine}: {leads:?}");
    }
    // The box for a run's first words keeps what is typed in `new-run`.
    assert!(presses.iter().any(|(id, call)| id.starts_with("home/") && &*call.tool == "save_data" && format!("{:?}", call.with).contains("new-run")), "the home page has the box that starts a run");
    assert!(!ids("pages").contains(&"gallery".to_string()) && ids("pages")[..2] == ["dashboard".to_string(), "home".to_string()], "{:?}", ids("pages"));
}

/// What the server page just drawn was filled with: a page's own. The
/// shell is the one kind to start, in a Linux machine inside the page; the
/// session says it is in the page and what its kernel uses; and the kernel
/// is known by whose it is; the session has a button that stops it.
fn the_sessions_page_is_a_browsers(cx: &gpui::App, session: &str) {
    let StateSource::Kept(store) = cx.global::<StateSource>();
    let loaded = state::load(store.as_ref(), &[]);
    let data = &loaded.data;
    let words = |object: &str, value: &str| data.records(object).iter().map(|record| record.words(value).to_string()).collect::<Vec<String>>();
    assert!(words("session-kinds", "name").is_empty(), "a browser has one instance, and it is there");
    assert_eq!(words("session-place", "here"), [dry_core::ui::LANGUAGES[0].say(crate::host::WHERE_A_SESSION_RUNS)]);
    assert_eq!((words("sessions", "mode"), words("sessions", "state")), (vec!["In this page".to_string()], vec!["Starting its Linux machine".to_string()]));
    assert_eq!(words("sessions", "uses"), ["Its Linux machine: 41 MB in use, of at most 2048 MB"]);
    assert_eq!(words("session", "about"), ["a Linux shell inside this page, in /home/user"]);
    assert_eq!(words("kernels", "belongs"), [format!("The Linux machine of the session {}", session.replace("shell-", "instance "))]);
    let presses: Vec<String> = loaded.ui.presses(data).into_iter().map(|(_, call)| call.tool.replace('-', "_")).collect();
    assert!(presses.iter().any(|tool| tool == "stop_session"), "{presses:?}");
}
