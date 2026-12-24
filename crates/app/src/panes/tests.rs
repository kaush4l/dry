//! The edges of the whole window's panes, moved as a person moves them, on the dashboard: the
//! frame's left column, and the narrow column inside the page. The state is a folder of the test's.

use std::path::PathBuf;

use dry_core::ui::{Element, Node, Part, pane};
use gpui::{AnyElement, AnyWindowHandle, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext};

use super::*;
use crate::view::Probe;
use crate::{StateSource, opening, state, view};

/// A folder of one test's own, gone with it.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new(test: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("dry-panes-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        Folder(root)
    }

    pub(crate) fn kept(&self) -> Arranged {
        state::read_or_new(state::open(&self.0).unwrap().as_ref(), state::ARRANGED)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The app's state is what `folder` keeps.
pub(crate) fn reads(folder: &Folder, cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        cx.set_global(StateSource::Folder(folder.0.clone()));
        cx.set_global(view::Asked(None));
        crate::reload(cx).unwrap();
    });
}

/// The app's window on what `folder` keeps, `across` px wide.
fn window<'a>(folder: &Folder, across: f32, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    reads(folder, cx);
    let window = cx.add_window(|window, cx| {
        let stage = cx.new(view::Stage::new);
        opening::keep_up(&stage, window, cx);
        gpui_component::Root::new(stage, window, cx)
    });
    let window: AnyWindowHandle = window.into();
    let cx = VisualTestContext::from_window(window, cx).into_mut();
    cx.simulate_resize(size(px(across), px(900.)));
    cx.run_until_parked();
    cx
}

/// How far right the pages' list goes: what is in the left column.
fn left_edge(cx: &mut VisualTestContext) -> f32 {
    cx.update(|window, cx| {
        let viewport = window.viewport_size();
        cx.set_global(Probe { width: viewport.width.into(), height: viewport.height.into(), ..Probe::default() });
        window.refresh();
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        let probe = cx.remove_global::<Probe>();
        let (_, pages) = probe.boxes.iter().find(|(id, _)| id.starts_with("frame/pages")).expect("the list of pages");
        f32::from(pages.right())
    })
}

fn drag(from: Point<Pixels>, by: f32, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for part in 1..=4 {
        cx.simulate_mouse_move(from + point(px(by * part as f32 / 4.), px(0.)), MouseButton::Left, Modifiers::default());
    }
    cx.simulate_mouse_up(from + point(px(by), px(0.)), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

/// The left column's edge: its gap is right of what is in it.
fn edge(cx: &mut VisualTestContext) -> Point<Pixels> {
    let gap = cx.update(|_, cx| cx.global::<CurrentLook>().0.size(dry_core::id::SPACE_GAP_LG));
    point(px(left_edge(cx) + gap - 1.), px(400.))
}

#[gpui::test]
fn a_dragged_edge_moves_stays_at_the_next_start_and_a_double_click_gives_it_back(cx: &mut TestAppContext) {
    let folder = Folder::new("dragged");
    let cx = window(&folder, 1300., cx);
    let (before, at) = (left_edge(cx), edge(cx));
    drag(at, 60., cx);
    let kept = folder.kept().pane("left").size.expect("the width is kept");
    assert!((left_edge(cx) - before - 60.).abs() < 3., "it moved from {before} to {}", left_edge(cx));

    // Read at the next start.
    cx.update(|_, cx| {
        cx.set_global(CurrentArranged::default());
        crate::reload(cx).unwrap();
    });
    assert_eq!(cx.update(|_, cx| own_size("left", cx)), Some(kept));

    // Never past its bounds, however far the pointer goes.
    drag(edge(cx), 900., cx);
    assert_eq!(folder.kept().pane("left").size, Some(420.));

    let at = edge(cx);
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent { position: at, button: MouseButton::Left, modifiers: Modifiers::default(), click_count, first_mouse: false });
        cx.simulate_event(MouseUpEvent { position: at, button: MouseButton::Left, modifiers: Modifiers::default(), click_count });
    }
    cx.run_until_parked();
    assert_eq!(folder.kept().pane("left"), Kept::default());
    assert_eq!(left_edge(cx), before);
}

#[gpui::test]
fn a_pointer_takes_an_edge_from_either_side_of_its_line(cx: &mut TestAppContext) {
    let folder = Folder::new("sides");
    let cx = window(&folder, 1300., cx);
    for beside in [-3., 0., 3.] {
        cx.update(|_, cx| keep("left", None, cx));
        cx.run_until_parked();
        let at = edge(cx) + point(px(beside), px(0.));
        drag(at, 60., cx);
        let kept = folder.kept().pane("left").size;
        assert!(kept.is_some_and(|size| (size - 300.).abs() < 6.), "taken {beside} px from the line: {kept:?}");
    }
}

#[gpui::test]
fn a_finger_moves_an_edge_and_one_that_is_cancelled_moves_nothing(cx: &mut TestAppContext) {
    let folder = Folder::new("finger");
    let cx = window(&folder, 1300., cx);
    let (before, start_position) = (left_edge(cx), edge(cx) + point(px(6.), px(0.)));
    let mut touch = |phase, by: f32| {
        cx.simulate_event(TouchDragEvent { phase, start_position, position: start_position + point(px(by), px(0.)) });
        cx.run_until_parked();
    };
    touch(TouchPhase::Started, 0.);
    touch(TouchPhase::Moved, 40.);
    touch(TouchPhase::Cancelled, 40.);
    assert_eq!(folder.kept(), Arranged::default());
    touch(TouchPhase::Started, 0.);
    touch(TouchPhase::Moved, 20.);
    touch(TouchPhase::Moved, 48.);
    touch(TouchPhase::Ended, 48.);
    assert_eq!(folder.kept().pane("left").size, Some(240. + 48.));
    assert_eq!(left_edge(cx), before + 48.);
}

#[gpui::test]
fn the_arrows_move_the_edge_the_keyboard_is_on(cx: &mut TestAppContext) {
    let folder = Folder::new("keys");
    let cx = window(&folder, 1300., cx);
    // Tab reaches it among the rest; an arrow on another control changes no pane.
    for _ in 0..60 {
        cx.simulate_keystrokes("tab right");
        cx.run_until_parked();
        if folder.kept().pane("left").size.is_some() {
            break;
        }
    }
    assert_eq!(folder.kept().pane("left").size, Some(240. + STEP));
    cx.simulate_keystrokes("shift-right");
    cx.run_until_parked();
    assert_eq!(folder.kept().pane("left").size, Some(240. + STEP + LARGE_STEP));
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    assert_eq!(folder.kept().pane("left").size, Some(160.));
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    assert_eq!(folder.kept().pane("left"), Kept::default());
}

#[gpui::test]
fn the_page_follows_the_window_and_the_window_is_kept_once_it_stands_still(cx: &mut TestAppContext) {
    let folder = Folder::new("window");
    let cx = window(&folder, 1300., cx);
    // Wide, then as narrow as a phone turned sideways, then as one held upright.
    for (across, down) in [(1300., 900.), (844., 390.), (390., 844.)] {
        cx.simulate_resize(size(px(across), px(down)));
        assert!(left_edge(cx) <= across, "at {across}");
    }
    assert_eq!(folder.kept().window.width, None);
    cx.executor().advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    let kept = folder.kept().window;
    assert_eq!((kept.width.as_deref(), kept.height.as_deref()), (Some("390"), Some("844")));
}

/// A window of nothing but what `draws` gives, 1500 px wide.
struct Drawn(Box<dyn Fn(&mut Window, &mut App) -> AnyElement>);

impl Render for Drawn {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child((self.0)(window, cx))
    }
}

fn drawn<'a>(folder: &Folder, draws: impl Fn(&mut Window, &mut App) -> AnyElement + 'static, cx: &'a mut TestAppContext) -> &'a mut VisualTestContext {
    reads(folder, cx);
    let window: AnyWindowHandle = cx.add_window(|window, cx| gpui_component::Root::new(cx.new(|_| Drawn(Box::new(draws))), window, cx)).into();
    let cx = VisualTestContext::from_window(window, cx).into_mut();
    cx.simulate_resize(size(px(1500.), px(900.)));
    cx.run_until_parked();
    cx
}

/// The piece pinned over the messages, 60 px high, as the chat draws it: as high as it is until it
/// is sized.
fn pinned(window: &mut Window, cx: &mut App) -> AnyElement {
    let fitted = fit(900., &[pane::CHAT_PINNED], cx).unwrap()[0];
    let place = div().w_full().border_b_1().debug_selector(|| "pinned".into()).child(div().h(px(60.)));
    let place = if own_size("chat-pinned", cx).is_some() { place.h(px(fitted.size)) } else { place.max_h(px(fitted.size)) };
    with_handle(fitted, HandleEdge::Trailing, place, window, cx).into_any_element()
}

#[gpui::test]
fn a_pane_drawn_lower_than_its_size_is_moved_from_where_its_edge_is(cx: &mut TestAppContext) {
    let folder = Folder::new("pinned");
    let cx = drawn(&folder, pinned, cx);
    assert_eq!(cx.debug_bounds("pinned").unwrap().size.height, px(61.));
    let start_position = point(px(400.), px(60.));
    for (phase, by) in [(TouchPhase::Started, 0.), (TouchPhase::Moved, 45.), (TouchPhase::Ended, 45.)] {
        cx.simulate_event(TouchDragEvent { phase, start_position, position: start_position + point(px(0.), px(by)) });
        cx.run_until_parked();
    }
    assert_eq!(folder.kept().pane("chat-pinned").size, Some(61. + 45.));

    // The same by an arrow.
    cx.update(|_, cx| keep("chat-pinned", None, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("tab shift-down");
    cx.run_until_parked();
    assert_eq!(folder.kept().pane("chat-pinned").size, Some(61. + LARGE_STEP));
}

/// A page's `columns`, by the id of the element: a narrow one, then a wide one, a line in each.
fn columns(id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
    let line = |of: &str| Node { id: format!("{id}/{of}").into(), region: Region::Content, element: Element::Skeleton };
    let part = |words: &str| Part { words: words.into(), call: None, holds: [line(words)].into() };
    let node = Node { id: id.into(), region: Region::Content, element: Element::Columns { holds: [part("narrow"), part("wide")].into() } };
    div().w(px(750.)).child(crate::elements::draw(&node, &mut crate::components::Typed::default(), window, cx)).into_any_element()
}

#[gpui::test]
fn of_two_columns_on_the_screen_the_edge_that_is_dragged_is_the_one_that_is_heard(cx: &mut TestAppContext) {
    let folder = Folder::new("columns");
    let both = |window: &mut Window, cx: &mut App| div().flex().child(columns("one/1", window, cx)).child(columns("two/1", window, cx)).into_any_element();
    // (Laid out as for the check, so nothing is still on its way in.)
    cx.update(|cx| cx.set_global(Probe::of(1500., 900.)));
    let cx = drawn(&folder, both, cx);
    let size = |folder: &Folder| folder.kept().pane("columns-narrow").size.expect("the width is kept");
    let edge = pane::COLUMNS_NARROW.size;
    for left in [0., 750.] {
        cx.update(|_, cx| keep("columns-narrow", None, cx));
        cx.run_until_parked();
        drag(point(px(left + edge - 1.), px(5.)), 40., cx);
        assert!((size(&folder) - edge - 40.).abs() < 3., "dragged at {left}, to {}", size(&folder));
        // By finger too.
        cx.update(|_, cx| keep("columns-narrow", None, cx));
        cx.run_until_parked();
        let start_position = point(px(left + edge), px(5.));
        for (phase, by) in [(TouchPhase::Started, 0.), (TouchPhase::Moved, 40.), (TouchPhase::Ended, 40.)] {
            cx.simulate_event(TouchDragEvent { phase, start_position, position: start_position + point(px(by), px(0.)) });
            cx.run_until_parked();
        }
        assert_eq!(size(&folder), edge + 40., "by finger at {left}");
    }
}

/// What fits is known only once the page was laid out: it is drawn again then, though nothing else
/// asks for it. A window that is zoomed or turned jumps to its size, and nothing follows.
#[gpui::test]
fn what_says_how_large_it_is_drawn_is_drawn_again_when_that_changed(cx: &mut TestAppContext) {
    let folder = Folder::new("seen");
    let seen = Rc::new(Cell::new(Size::default()));
    let draws = {
        let seen = seen.clone();
        move |_: &mut Window, _: &mut App| {
            let (now, known) = (seen.clone(), seen.get());
            let shows = div().debug_selector(|| "shows".into()).h(px(10.)).w(known.width / 2.);
            div().size_full().relative().child(sees_size(move |size, _| now.replace(size) != size)).child(shows).into_any_element()
        }
    };
    let cx = drawn(&folder, draws, cx);
    for across in [1500., 700.] {
        cx.simulate_resize(size(px(across), px(900.)));
        cx.run_until_parked();
        assert_eq!(cx.debug_bounds("shows").unwrap().size.width, px(across / 2.));
    }
}
