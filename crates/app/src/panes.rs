//! panes.rs: the panes whose edge the person can drag, on every page and in
//! the frame: how large each is now, its handle, and what is kept.
//!
//! ```text
//!   ui/panes.md, ui/layout.md   the size a pane opens at, and its bounds
//!   state/window.md             the person's own ──► CurrentArranged, at each reload
//!
//!   dragged, by pointer or finger ──► Dragged: drawn at once ──► let go ─┐
//!   an arrow, Enter or a double click on the edge ───────────────────────┼─► set_preferences { panes }
//!   a button that puts a pane away or brings it back ────────────────────┘        ──► kept, then a reload
//! ```
//!
//! What a page does: it asks `fit` how large its panes are in the room it
//! has, and draws each with `with_handle`, which adds the handle on the
//! pane's inner edge. The workspace's panes are not these: the person makes
//! and splits them, and `workspace/` keeps their shares.

use std::cell::Cell;
use std::rc::Rc;

use dry_core::ui::{Area, Pane, fit_panes, word};
use dry_core::{Arranged, Kept, Region};
use gpui::{
    App, AppContext as _, Axis, Bounds, Context, Div, DragMoveEvent, Global, HitboxBehavior, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Point, Render, SharedString, Size, StatefulInteractiveElement, Styled,
    TouchDragEvent, TouchPhase, Window, canvas, div, point, px, size,
};
use gpui_component::InteractiveElementExt as _;
use gpui_component::resizable::{HandleEdge, resize_handle};
use serde_json::json;

use crate::bridge::{CurrentLook, hsla};

/// How far an arrow moves an edge, and with shift, in px.
const STEP: f32 = 16.;
const LARGE_STEP: f32 = 64.;

/// How near an edge a finger takes hold of it, on either side, in px: a
/// finger is wider than the line a pointer finds.
const FINGER: Pixels = px(12.);

/// How the person arranged the app, as the last reload read it.
#[derive(Default)]
pub struct CurrentArranged(pub Arranged);

impl Global for CurrentArranged {}

/// The pane whose edge is being dragged, and how large it is meanwhile.
/// Apart from what is kept, so a reload under way does not take the edge
/// out of the person's hand.
struct Dragged {
    pane: &'static str,
    size: f32,
    is_touched: bool,
}

impl Global for Dragged {}

/// What is kept of the pane `name`: as shipped, until something is.
fn kept(name: &str, cx: &App) -> Kept {
    cx.try_global::<CurrentArranged>().map(|arranged| arranged.0.pane(name)).unwrap_or_default()
}

/// The size the person gave the pane `name`: the one it is dragged to now,
/// or the one kept.
pub fn own_size(name: &str, cx: &App) -> Option<f32> {
    cx.try_global::<Dragged>().filter(|dragged| dragged.pane == name).map(|dragged| dragged.size).or_else(|| kept(name, cx).size)
}

/// Whether the person put `pane` away.
pub fn is_folded(pane: &Pane, cx: &App) -> bool {
    pane.folds && kept(pane.name, cx).is_folded
}

/// A column of the frame as a pane: its size is kept the same way. What it
/// leaves is the frame's to say (`Layout::fit`).
pub fn of_the_frame(region: Region, area: Area) -> Pane {
    Pane { name: region.name(), is_height: false, size: area.size, is_share: false, min: area.min, max: area.max, leaves: 0., folds: false }
}

/// One pane of a screen, in the room the screen has now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fitted {
    pub pane: Pane,
    /// How large it is drawn, in px.
    pub size: f32,
    /// How large it could be dragged here, with what is beside it at its
    /// least.
    pub most: f32,
}

/// How large each of `panes` is in `room` px, in their order. `None`: not
/// even their least sizes fit, so the screen shows fewer at once. The one
/// last in `ui/panes.md` narrows first, so give them in the file's order.
pub fn fit(room: f32, panes: &[Pane], cx: &App) -> Option<Vec<Fitted>> {
    let leaves = panes.iter().map(|pane| pane.leaves).fold(0., f32::max);
    let wanted: Vec<(f32, f32)> = panes.iter().map(|pane| (pane.min, pane.wants(own_size(pane.name, cx), room))).collect();
    let sizes = fit_panes(room, leaves, &wanted)?;
    let fitted = |(at, size): (usize, f32)| {
        // As large as it gets when it asks for all there is.
        let mut asked = wanted.clone();
        asked[at].1 = panes[at].max;
        let most = fit_panes(room, leaves, &asked).map_or(size, |sizes| sizes[at]);
        Fitted { pane: panes[at], size, most }
    };
    Some(sizes.into_iter().enumerate().map(fitted).collect())
}

/// Whether `panes` fit side by side in `room` px at their least.
pub fn fits(room: f32, panes: &[Pane]) -> bool {
    let least: Vec<(f32, f32)> = panes.iter().map(|pane| (pane.min, pane.min)).collect();
    fit_panes(room, panes.iter().map(|pane| pane.leaves).fold(0., f32::max), &least).is_some()
}

/// A layer over what it is put in, that tells `sees` how large that is each
/// time it is drawn. `sees` answers whether that is new: the window is then
/// drawn again, at once. (Asked for while it is drawn, GPUI would leave that
/// to whatever draws it next.)
pub fn sees_size(sees: impl Fn(Size<Pixels>, &mut App) -> bool + 'static) -> impl IntoElement {
    let seen = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        if sees(bounds.size, cx) {
            window.defer(cx, |window, _| window.refresh());
        }
    };
    canvas(seen, |_, _, _, _| {}).absolute().inset_0()
}

/// `size` for the pane, held to what it may be here.
fn held(fitted: &Fitted, size: f32) -> f32 {
    size.min(fitted.most).max(fitted.pane.min).round()
}

/// An edge being dragged, by its own name: two panes may have one size, and
/// only one of them has the edge under the pointer. Also what shows there
/// meanwhile: nothing, the pane itself moves.
#[derive(Clone)]
struct Drag(SharedString);

impl Render for Drag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// How large a pane in `bounds` is with its `edge` at `at`.
fn reached(edge: HandleEdge, is_height: bool, bounds: Bounds<Pixels>, at: Point<Pixels>) -> f32 {
    f32::from(match (edge, is_height) {
        (HandleEdge::Trailing, false) => at.x - bounds.left(),
        (HandleEdge::Leading, false) => bounds.right() - at.x,
        (HandleEdge::Trailing, true) => at.y - bounds.top(),
        (HandleEdge::Leading, true) => bounds.bottom() - at.y,
    })
}

/// The band around the edge of a pane in `bounds` that a finger takes.
fn finger_band(edge: HandleEdge, is_height: bool, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let (across, along) = (bounds.size.width, bounds.size.height);
    match (edge, is_height) {
        (HandleEdge::Trailing, false) => Bounds::new(point(bounds.right() - FINGER, bounds.top()), size(FINGER * 2., along)),
        (HandleEdge::Leading, false) => Bounds::new(point(bounds.left() - FINGER, bounds.top()), size(FINGER * 2., along)),
        (HandleEdge::Trailing, true) => Bounds::new(point(bounds.left(), bounds.bottom() - FINGER), size(across, FINGER * 2.)),
        (HandleEdge::Leading, true) => Bounds::new(point(bounds.left(), bounds.top() - FINGER), size(across, FINGER * 2.)),
    }
}

/// `drawn`, which is the pane, with the handle on its inner `edge`: the
/// frame's own, dragged by pointer or finger, and moved by the arrows once
/// Tab has reached it.
pub fn with_handle(fitted: Fitted, edge: HandleEdge, drawn: Div, window: &mut Window, cx: &mut App) -> Div {
    with_own_handle(fitted.pane.name.into(), fitted, edge, drawn, window, cx)
}

/// The same, for a pane there may be more than one of on the screen: `own`
/// names the edge of this one, and no other's.
pub fn with_own_handle(own: SharedString, fitted: Fitted, edge: HandleEdge, mut drawn: Div, window: &mut Window, cx: &mut App) -> Div {
    let Pane { name, is_height, folds, .. } = fitted.pane;
    keep_when_let_go(name, window, cx);
    let ring = hsla(cx.global::<CurrentLook>().0.color(dry_core::id::COLOR_ACCENT));
    let label = crate::chat::ink::language(cx).fill(word::PANES_EDGE, &[("name", name)]);
    // An arrow moves the edge its own way, whichever side the pane is on.
    let grows = if matches!(edge, HandleEdge::Trailing) { 1. } else { -1. };
    // Where the edge is moved from: where it is, which is less than the size
    // where the pane is drawn only as large as what is in it.
    let seen = Rc::new(Cell::new(fitted.size));
    let borders = borders(&mut drawn, is_height, window);
    let sees = {
        let seen = seen.clone();
        move |inside: Bounds<Pixels>| {
            let inside = if is_height { inside.size.height } else { inside.size.width };
            seen.set(fitted.size.min((inside + borders).into()));
        }
    };
    let from = seen.clone();
    let keys = move |event: &KeyDownEvent, _: &mut Window, cx: &mut App| {
        let step = if event.keystroke.modifiers.shift { LARGE_STEP } else { STEP };
        let wanted = match (event.keystroke.key.as_str(), is_height) {
            ("left", false) | ("up", true) => Some(from.get() - step * grows),
            ("right", false) | ("down", true) => Some(from.get() + step * grows),
            ("home", _) => Some(fitted.pane.min),
            ("end", _) => Some(fitted.most),
            ("backspace" | "delete", _) => None,
            ("enter", _) if folds => {
                cx.stop_propagation();
                return fold(name, true, cx);
            }
            _ => return,
        };
        cx.stop_propagation();
        keep(name, wanted.map(|size| held(&fitted, size)), cx);
    };
    let axis = if is_height { Axis::Vertical } else { Axis::Horizontal };
    let handle = resize_handle::<Drag, Drag>((own.clone(), 1usize), axis)
        .on_drag(Drag(own.clone()), |drag, _, _, cx| cx.new(|_| drag.clone()))
        .on_double_click(move |_, _, cx| keep(name, None, cx))
        .tab_index(0)
        .role(gpui::Role::Splitter)
        .aria_label(label)
        .focus_visible(move |handle| handle.bg(ring))
        .on_key_down(keys);
    drawn
        .relative()
        .child(on_the_line(edge, is_height, borders).child(handle))
        .child(for_fingers(own.clone(), fitted, edge, sees, seen))
        .on_drag_move(move |moved: &DragMoveEvent<Drag>, window, cx| {
            if moved.drag(cx).0 == own {
                let size = held(&fitted, reached(edge, is_height, moved.bounds, moved.event.position));
                cx.set_global(Dragged { pane: name, size, is_touched: false });
                window.refresh();
            }
        })
}

/// A place on the line of a pane's `edge`, which is its border where it has
/// one. The handle in it has as much of its band on either side of the line,
/// so a pointer that is on the line, or just past it, takes it too.
fn on_the_line(edge: HandleEdge, is_height: bool, border: Pixels) -> Div {
    let line = div().absolute();
    let line = if is_height { line.left_0().w_full().h(px(1.)) } else { line.top_0().h_full().w(px(1.)) };
    match (edge, is_height) {
        (HandleEdge::Trailing, false) => line.right(-border),
        (HandleEdge::Leading, false) => line.left(-border),
        (HandleEdge::Trailing, true) => line.bottom(-border),
        (HandleEdge::Leading, true) => line.top(-border),
    }
}

/// How much of a pane's size its borders are, across or down.
fn borders(drawn: &mut Div, is_height: bool, window: &Window) -> Pixels {
    let widths = &drawn.style().border_widths;
    let both = if is_height { [widths.top, widths.bottom] } else { [widths.left, widths.right] };
    both.into_iter().flatten().fold(Pixels::ZERO, |sum, width| sum + width.to_pixels(window.rem_size()))
}

/// What a finger does to the edge of a pane. `sees` is told what is inside
/// the pane's borders each time it is drawn, and `seen` is then how large
/// the pane is.
fn for_fingers(own: SharedString, fitted: Fitted, edge: HandleEdge, sees: impl Fn(Bounds<Pixels>) + 'static, seen: Rc<Cell<f32>>) -> impl IntoElement {
    let Pane { name, is_height, .. } = fitted.pane;
    let along = move |moved: Point<Pixels>| {
        let moved = f32::from(if is_height { moved.y } else { moved.x });
        if matches!(edge, HandleEdge::Trailing) { moved } else { -moved }
    };
    let band = move |bounds| {
        sees(bounds);
        finger_band(edge, is_height, bounds)
    };
    fingers(own, move || seen.get(), band, move |touch, window, cx| match touch {
        // From where the edge was, not from where in the band the finger is.
        Touch::Moved { from, by } => cx.set_global(Dragged { pane: name, size: held(&fitted, from + along(by)), is_touched: true }),
        Touch::Ended => {
            let size = cx.remove_global::<Dragged>().size;
            window.defer(cx, move |_, cx| keep(name, Some(size), cx));
        }
        Touch::Cancelled => drop(cx.remove_global::<Dragged>()),
    })
}

/// What a finger that took an edge does.
pub enum Touch {
    /// It is `by` px from where it took the edge, which was at `from` then.
    Moved { from: f32, by: Point<Pixels> },
    Ended,
    Cancelled,
}

/// The edge a finger holds: which, and where it was when it was taken.
struct Held {
    edge: SharedString,
    from: f32,
}

impl Global for Held {}

/// A layer over what it is put in, for the fingers: a touch that begins in
/// the `band` is claimed before it becomes a scroll, and `does` hears it
/// until it ends. It takes no press of its own. `edge` names what is
/// moved, and no other edge; `from` says where that is now.
pub fn fingers(edge: SharedString, from: impl Fn() -> f32 + 'static, band: impl Fn(Bounds<Pixels>) -> Bounds<Pixels> + 'static, does: impl Fn(Touch, &mut Window, &mut App) + 'static) -> impl IntoElement {
    canvas(
        move |bounds, window, _| window.insert_hitbox(band(bounds), HitboxBehavior::Normal),
        move |_, band, window, _| {
            window.on_mouse_event(move |touch: &TouchDragEvent, phase, window, cx| {
                if !phase.bubble() {
                    return;
                }
                let held = cx.try_global::<Held>().filter(|held| held.edge == edge).map(|held| held.from);
                let by = touch.position - touch.start_position;
                match (touch.phase, held) {
                    // (What lies over the pane, as the palette does, keeps its own touches.)
                    (TouchPhase::Started, _) if !window.default_prevented() && band.is_hovered_at(touch.start_position, window) => {
                        let from = from();
                        cx.set_global(Held { edge: edge.clone(), from });
                        does(Touch::Moved { from, by }, window, cx);
                    }
                    (TouchPhase::Moved, Some(from)) => does(Touch::Moved { from, by }, window, cx),
                    (TouchPhase::Ended | TouchPhase::Cancelled, Some(_)) => {
                        cx.remove_global::<Held>();
                        does(if touch.phase == TouchPhase::Ended { Touch::Ended } else { Touch::Cancelled }, window, cx);
                    }
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
                window.refresh();
            });
        },
    )
    .absolute()
    .inset_0()
}

/// A pointer's drag of the pane `name` that ended is kept. (The window is
/// drawn again when a drag ends, wherever the pointer was.)
fn keep_when_let_go(name: &'static str, window: &mut Window, cx: &mut App) {
    let is_over = cx.try_global::<Dragged>().is_some_and(|dragged| dragged.pane == name && !dragged.is_touched) && !cx.has_active_drag();
    if is_over {
        // Drawn where it was let go until it is kept, so it does not jump back for a frame.
        window.defer(cx, move |_, cx| {
            if cx.try_global::<Dragged>().is_some_and(|dragged| dragged.pane == name) {
                let size = cx.global::<Dragged>().size;
                keep(name, Some(size), cx);
                cx.remove_global::<Dragged>();
            }
        });
    }
}

/// Give the pane `name` this size from now on; `None`: the shipped one again.
fn keep(name: &str, size: Option<f32>, cx: &mut App) {
    say(name, size.map(|size| size.to_string()).unwrap_or_default(), cx);
}

/// Put the pane `name` away, or bring it back.
pub fn fold(name: &str, is_away: bool, cx: &mut App) {
    say(name, if is_away { "folded" } else { "open" }.to_string(), cx);
}

/// Every change is the tool's, as a press on a page is.
fn say(name: &str, size: String, cx: &mut App) {
    crate::chat::ink::pick(json!({ "panes": [{ "pane": name, "size": size }] }), cx);
    cx.refresh_windows();
}

// They use GPUI's own window for tests, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
#[path = "panes/tests.rs"]
pub(crate) mod moved;

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::pane;
    use gpui::TestAppContext;

    use super::*;

    fn arranged(cx: &mut TestAppContext, panes: &[(&str, Option<f32>)]) {
        let mut arranged = Arranged::default();
        for (name, size) in panes {
            arranged.keep_pane(name, Kept { size: *size, is_folded: false });
        }
        cx.update(|cx| cx.set_global(CurrentArranged(arranged)));
    }

    #[gpui::test]
    fn the_talk_is_the_widest_a_person_reads_and_nothing_is_cut_off(cx: &mut TestAppContext) {
        let panes = [pane::CHAT_TALK, pane::CHAT_FILES];
        // The room the chat has in windows 1280, 1500 and 1920 px wide.
        for room in [972., 1192., 1612.] {
            let fitted = cx.update(|cx| fit(room, &panes, cx)).unwrap();
            let left = room - fitted[0].size - fitted[1].size;
            assert!(fitted[0].size >= room * 0.4 && fitted[0].size > fitted[1].size, "{fitted:?}");
            assert!(left >= pane::CHAT_TALK.leaves, "{left} px stay in {room}");
        }
        assert!(cx.update(|cx| fit(700., &panes, cx)).is_none());
        assert!(!fits(700., &panes) && fits(972., &panes));
    }

    #[gpui::test]
    fn a_pane_dragged_as_wide_as_it_goes_leaves_the_others_their_least(cx: &mut TestAppContext) {
        let panes = [pane::CHAT_TALK, pane::CHAT_FILES];
        arranged(cx, &[("chat-talk", Some(1400.))]);
        let fitted = cx.update(|cx| fit(1192., &panes, cx)).unwrap();
        assert_eq!(fitted[0].size, 1192. - pane::CHAT_FILES.min - 360.);
        assert_eq!((fitted[0].size, fitted[1].size), (fitted[0].most, pane::CHAT_FILES.min));
        assert_eq!(held(&fitted[0], 5000.), fitted[0].most);
        assert_eq!(held(&fitted[0], 1.), pane::CHAT_TALK.min);
        // The size is kept, not the one it was drawn at: a wide window gives it back.
        assert_eq!(cx.update(|cx| fit(2600., &panes, cx)).unwrap()[0].size, 1400.);
    }

    #[test]
    fn an_edge_follows_the_pointer_on_whichever_side_it_is() {
        let bounds = Bounds::new(point(px(100.), px(50.)), size(px(300.), px(200.)));
        let at = point(px(340.), px(90.));
        assert_eq!(reached(HandleEdge::Trailing, false, bounds, at), 240.);
        assert_eq!(reached(HandleEdge::Leading, false, bounds, at), 60.);
        assert_eq!(reached(HandleEdge::Trailing, true, bounds, at), 40.);
        assert_eq!(reached(HandleEdge::Leading, true, bounds, at), 160.);
    }
}
