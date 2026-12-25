//! opening.rs: where the window opens and how large, and keeping where the
//! person left it. On a computer only (`host::HAS_WINDOWS`): a phone and a
//! browser give the app its room, and it follows that.
//!
//! ```text
//!   state/window.md ──► place: held to a screen there is ──► the window opens
//!   moved, resized ──► still for a moment ──► keep ──► state/window.md
//!   closed, quit ─────────────────────────────┘
//! ```

use std::time::Duration;

use dry_core::{Arranged, Spot};
use gpui::{App, AsyncApp, Bounds, DisplayId, Entity, Pixels, Size, Task, Window, WindowBounds, point, px, size};

use crate::panes::CurrentArranged;
use crate::state;
use crate::view::Stage;

/// How large the window opens the first time, as the screen allows.
const FIRST: Size<Pixels> = size(px(1120.), px(860.));

/// The least it can be made: a page still reads, as on a phone.
pub const LEAST: Size<Pixels> = size(px(360.), px(420.));

/// How long the window stands still before its place is kept: a drag of it
/// says where it is many times a second.
const STILL: Duration = Duration::from_millis(500);

/// What `Spot::fills` says of a window that fills its screen.
const FULL_SCREEN: &str = "screen";
const ZOOMED: &str = "window";

/// A window in which a picture this wide can be taken: as it opens for the first time, and wider where that is not enough.
pub fn as_wide_as(width: f32) -> Spot {
    let words = |length: f32| Some(length.to_string());
    Spot { left: words(0.), top: words(0.), width: words(width.max(FIRST.width.into())), height: words(FIRST.height.into()), ..Spot::default() }
}

/// Where the window opens, and on which screen: as it was left, held to
/// what that screen shows; in the middle of the first screen, when it was
/// never left anywhere or its screen is gone.
pub fn place(spot: &Spot, cx: &App) -> (WindowBounds, Option<DisplayId>) {
    let known = cx.displays().into_iter().find(|screen| screen.uuid().is_ok_and(|name| Some(name.to_string()) == spot.screen));
    let bounds = match (&known, spot.rect()) {
        (Some(screen), Some(rect)) => bounds_of(held_to(rect, rect_of(screen.visible_bounds()))),
        // Its size is kept, though its place is on no screen any more.
        (None, Some([_, _, width, height])) => {
            let room = cx.primary_display().map(|screen| screen.visible_bounds().size);
            let held = |wanted: f32, room: Option<Pixels>| px(room.map_or(wanted, |room| wanted.min(room.into())));
            Bounds::centered(None, size(held(width, room.map(|room| room.width)), held(height, room.map(|room| room.height))), cx)
        }
        (_, None) => Bounds::centered(None, FIRST, cx),
    };
    let opens = match spot.fills.as_deref() {
        Some(FULL_SCREEN) => WindowBounds::Fullscreen(bounds),
        Some(ZOOMED) => WindowBounds::Maximized(bounds),
        _ => WindowBounds::Windowed(bounds),
    };
    (opens, known.map(|screen| screen.id()))
}

/// A window's left, top, width and height, inside `screen`'s: no larger
/// than it, no smaller than a window gets, and moved in where it hung out.
fn held_to(rect: [f32; 4], screen: [f32; 4]) -> [f32; 4] {
    let along = |at: usize, least: Pixels| {
        let length = rect[at + 2].max(least.into()).min(screen[at + 2]);
        (rect[at].clamp(screen[at], screen[at] + screen[at + 2] - length), length)
    };
    let ((left, width), (top, height)) = (along(0, LEAST.width), along(1, LEAST.height));
    [left, top, width, height]
}

fn rect_of(bounds: Bounds<Pixels>) -> [f32; 4] {
    [bounds.origin.x, bounds.origin.y, bounds.size.width, bounds.size.height].map(f32::from)
}

fn bounds_of([left, top, width, height]: [f32; 4]) -> Bounds<Pixels> {
    Bounds::new(point(px(left), px(top)), size(px(width), px(height)))
}

/// Keep where the window is each time it was moved or resized and stands
/// still again, and as it closes or the app quits.
pub fn keep_up(view: &Entity<Stage>, window: &mut Window, cx: &mut App) {
    // (Asked before anything can have moved it, or made it fill its screen.)
    let opened = window.window_bounds().get_bounds();
    window.on_window_should_close(cx, move |window, cx| {
        keep(opened, window, cx);
        true
    });
    let handle = window.window_handle();
    cx.on_app_quit(move |cx| {
        // (It fails only when the window was closed before, which kept it.)
        let _ = handle.update(cx, |_, window, cx| keep(opened, window, cx));
        async {}
    })
    .detach();
    view.update(cx, |_, cx| {
        let mut waits: Option<Task<()>> = None;
        cx.observe_window_bounds(window, move |_, _, cx| {
            // (A task that is replaced is given up: only the last one keeps.)
            let given_up = waits.replace(cx.spawn(async move |_, cx: &mut AsyncApp| {
                cx.background_executor().timer(STILL).await;
                let _ = handle.update(cx, |_, window, cx| keep(opened, window, cx));
            }));
            drop(given_up);
        })
        .detach();
    });
}

/// How the window is now, over how it was: one that fills its screen keeps
/// the size it goes back to. Until a place is kept that is `opened`, where
/// the window opened.
fn spot(was: &Spot, opened: Bounds<Pixels>, now: WindowBounds, is_zoomed: bool, screen: Option<String>) -> Spot {
    let (bounds, fills) = match now {
        WindowBounds::Fullscreen(before) => (before, Some(FULL_SCREEN)),
        WindowBounds::Maximized(before) => (before, Some(ZOOMED)),
        WindowBounds::Windowed(bounds) => (bounds, is_zoomed.then_some(ZOOMED)),
    };
    // (On a Mac a zoomed window says only how large it is zoomed, and one
    // made full screen from there says that is what it goes back to.)
    let says_so = match fills {
        Some(ZOOMED) => false,
        Some(_) => was.fills.is_none(),
        None => true,
    };
    let rect = if says_so { rect_of(bounds) } else { was.rect().unwrap_or(rect_of(opened)) };
    let [left, top, width, height] = rect.map(|length| Some(length.round().to_string()));
    Spot { left, top, width, height, fills: fills.map(str::to_string), screen }
}

/// Keep where the window is, when that is not what is kept.
fn keep(opened: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let was = cx.global::<CurrentArranged>().0.window.clone();
    let screen = window.display(cx).and_then(|screen| screen.uuid().ok()).map(|name| name.to_string());
    let now = spot(&was, opened, window.window_bounds(), window.is_maximized(), screen);
    if now == was {
        return;
    }
    let kept = crate::with_store(cx, |store| {
        // (Read again: another program may have arranged the panes meanwhile.)
        let mut arranged: Arranged = state::changeable(state::read_or_new(store, state::ARRANGED))?;
        arranged.window = now.clone();
        state::write(store, state::ARRANGED, None, &arranged)
    });
    // Said once: what cannot be kept now cannot at the next move either.
    cx.global_mut::<CurrentArranged>().0.window = now;
    if let Err(problem) = kept.and_then(|kept| kept) {
        crate::report(&format!("where the window is was not kept: {problem}"));
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::*;

    const SCREEN: [f32; 4] = [0., 30., 1728., 1050.];

    #[test]
    fn a_window_left_partly_or_wholly_off_the_screen_opens_inside_it() {
        assert_eq!(held_to([100., 60., 1200., 900.], SCREEN), [100., 60., 1200., 900.]);
        assert_eq!(held_to([1500., 700., 1200., 900.], SCREEN), [528., 180., 1200., 900.]);
        assert_eq!(held_to([-3000., -50., 1200., 900.], SCREEN), [0., 30., 1200., 900.]);
    }

    #[test]
    fn a_window_larger_than_the_screen_takes_all_of_it_and_one_too_small_gets_the_least() {
        assert_eq!(held_to([200., 200., 2560., 1440.], SCREEN), SCREEN);
        assert_eq!(held_to([200., 200., 20., 20.], SCREEN), [200., 200., 360., 420.]);
        // Even on a screen smaller than that.
        assert_eq!(held_to([0., 0., 900., 900.], [0., 0., 320., 400.]), [0., 0., 320., 400.]);
    }

    #[gpui::test]
    fn it_opens_as_it_was_left_where_that_screen_is_there(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let first = place(&Spot::default(), cx).0;
            assert!(matches!(first, WindowBounds::Windowed(bounds) if bounds.size == FIRST), "{first:?}");
            let screen = cx.displays().remove(0);
            let words = |number: &str| Some(number.to_string());
            let left = Spot { left: words("40"), top: words("50"), width: words("900"), height: words("700"), fills: None, screen: Some(screen.uuid().unwrap().to_string()) };
            let (opens, on) = place(&left, cx);
            assert!(matches!(opens, WindowBounds::Windowed(bounds) if rect_of(bounds) == [40., 50., 900., 700.]), "{opens:?}");
            assert_eq!(on, Some(screen.id()));
            let full = Spot { fills: words(FULL_SCREEN), ..left.clone() };
            assert!(matches!(place(&full, cx).0, WindowBounds::Fullscreen(_)));
            // Its screen is gone: the first one, in the middle, as large as it was.
            let (opens, on) = place(&Spot { screen: words("another"), left: words("-4000"), ..left }, cx);
            assert!(matches!(opens, WindowBounds::Windowed(bounds) if bounds.size == size(px(900.), px(700.)) && bounds.left() >= px(0.)), "{opens:?}");
            assert_eq!(on, None);
        });
    }

    /// On a Mac a zoomed window says only how large it is zoomed, and one made full screen from there
    /// says that is what it goes back to.
    #[test]
    fn a_window_that_fills_its_screen_keeps_the_size_it_had_before_even_when_none_was_kept_yet() {
        let (opened, moved, zoomed) = (bounds_of([304., 125., 1120., 860.]), bounds_of([40., 50., 900., 700.]), bounds_of(SCREEN));
        let spot = |was: &Spot, now, is_zoomed| spot(was, opened, now, is_zoomed, Some("one".into()));
        let says = |spot: &Spot| (spot.rect().map(bounds_of), spot.fills.clone());
        let fills = |how: &str| Some(how.to_string());

        let first = spot(&Spot::default(), WindowBounds::Windowed(zoomed), true);
        assert_eq!(says(&first), (Some(opened), fills(ZOOMED)));
        let left = spot(&first, WindowBounds::Windowed(moved), false);
        assert_eq!(says(&left), (Some(moved), None));
        let again = spot(&left, WindowBounds::Windowed(zoomed), true);
        assert_eq!(says(&again), (Some(moved), fills(ZOOMED)));

        // Full screen from there, kept twice, and back.
        let full = spot(&again, WindowBounds::Fullscreen(zoomed), false);
        let full = spot(&full, WindowBounds::Fullscreen(zoomed), false);
        assert_eq!(says(&full), (Some(moved), fills(FULL_SCREEN)));
        assert_eq!(says(&spot(&full, WindowBounds::Windowed(zoomed), true)), (Some(moved), fills(ZOOMED)));
        // Full screen as the first thing: what it was before.
        assert_eq!(says(&spot(&left, WindowBounds::Fullscreen(opened), false)), (Some(opened), fills(FULL_SCREEN)));
        assert_eq!(says(&spot(&Spot::default(), WindowBounds::Fullscreen(opened), false)), (Some(opened), fills(FULL_SCREEN)));
    }

    /// `--check` and `--picture` draw at the size the app opens at first, however the person left it.
    #[gpui::test]
    fn a_window_that_only_looks_opens_as_the_first_one_does(cx: &mut TestAppContext) {
        let folder = crate::panes::moved::Folder::new("looks");
        crate::panes::moved::reads(&folder, cx);
        let across = |cx: &mut TestAppContext| {
            cx.update(crate::open_window);
            cx.run_until_parked();
            let window = *cx.windows().last().unwrap();
            cx.update_window(window, |_, window, _| f32::from(window.viewport_size().width)).unwrap()
        };
        let first = across(cx);
        cx.update(|cx| {
            let words = |number: &str| Some(number.to_string());
            let screen = cx.displays()[0].uuid().unwrap().to_string();
            cx.global_mut::<CurrentArranged>().0.window = Spot { left: words("40"), top: words("50"), width: words("600"), height: words("700"), fills: None, screen: Some(screen) };
        });
        assert_eq!(across(cx), 600.);
        cx.update(|cx| cx.set_global(crate::OnceOpen(Box::new(|_| {}), None)));
        assert_eq!(across(cx), first);
    }
}
