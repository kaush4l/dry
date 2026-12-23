//! Where each pane goes: a layout and a box of px in, the box of every
//! pane, strip, terminal and divider out. Numbers only, so what is drawn
//! can be tried without a window (`drawn.rs` puts each pane at the box
//! this gives, and nothing else decides a place).
//!
//! ```text
//!   the room ┌──────────────────────┬─┬───────────────┐
//!            │ strip (the tabs)     │ │ strip         │   a split shares its room, less the
//!            ├──────────────────────┤ │───────────────┤   gaps, among its parts by their shares;
//!            │ content              │◄┼─ a divider:   │   a divider is the gap between two parts
//!            │  (a terminal: the    │ │  the gap      │
//!            │   letters that fit)  │ │               │
//!            └──────────────────────┴─┴───────────────┘
//! ```
//!
//! A pane is never drawn smaller than a few lines of a terminal
//! (`least`). When the room cannot give every pane that, or the window is
//! so narrow that its frame has folded a column into the content, the
//! panes are not shown side by side at all: the focused pane has the room
//! alone, under a row of marks that switch panes (`Shown::Alone`). The
//! layout is not changed by that: wide again, every pane is back.

use std::sync::{Mutex, PoisonError};

use super::{Layout, Node, Way};

/// The fewest letters across a pane is ever drawn with.
pub const LEAST_COLUMNS: usize = 20;

/// The fewest lines of a terminal a pane is ever drawn with: a prompt,
/// and a little of what came back.
pub const LEAST_LINES: usize = 4;

/// A box, in px, from the room's own corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

/// The sizes the boxes are made from, in px: the theme's and the font's,
/// measured by whoever draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    /// One letter of a terminal: how wide, how high.
    pub cell: (f32, f32),
    /// How high a pane's strip of tabs is.
    pub strip: f32,
    /// The room between two panes, which their divider is in.
    pub gap: f32,
    /// A terminal's padding, on each side.
    pub inset: f32,
    /// How high the row of marks is that switches panes, when one pane is shown alone.
    pub marks: f32,
}

/// A pane's line round it, on each side, in px.
pub const LINE: f32 = 1.;

/// One pane's boxes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneBox {
    /// Which pane, from 0, in reading order.
    pub pane: usize,
    /// All of it, its line included.
    pub whole: Rect,
    /// Its tabs, inside the line, at the top.
    pub strip: Rect,
    /// What its shown tab is drawn in: the rest.
    pub content: Rect,
}

/// One divider's boxes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DividerBox {
    /// Its number, from 1 (`moves::dividers`).
    pub number: usize,
    /// The way of its split: a row's divider stands, and moves across.
    pub way: Way,
    /// The gap it is in, between the two parts.
    pub band: Rect,
    /// How much room its split's parts share along its way: a hundredth
    /// of this is what `moves::resize` moves it by 1.
    pub shared: f32,
}

/// What is drawn of a layout in a room.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// Every pane, side by side as the layout says, and the dividers.
    Split { panes: Vec<PaneBox>, dividers: Vec<DividerBox> },
    /// The focused pane alone; over it, when there are other panes, the
    /// row of marks that switch to them.
    Alone { pane: PaneBox, marks: Option<Rect> },
}

impl Shown {
    /// The panes drawn: all of them, or the one.
    pub fn panes(&self) -> Vec<PaneBox> {
        match self {
            Shown::Split { panes, .. } => panes.clone(),
            Shown::Alone { pane, .. } => vec![*pane],
        }
    }
}

/// A pane's boxes in `whole`.
fn pane_box(pane: usize, whole: Rect, measure: &Measure) -> PaneBox {
    let inside = Rect { x: whole.x + LINE, y: whole.y + LINE, w: (whole.w - 2. * LINE).max(0.), h: (whole.h - 2. * LINE).max(0.) };
    let strip = Rect { h: measure.strip.min(inside.h), ..inside };
    let content = Rect { y: inside.y + strip.h, h: inside.h - strip.h, ..inside };
    PaneBox { pane, whole, strip, content }
}

/// The least a pane is drawn at, across and down: `LEAST_COLUMNS` letters
/// by `LEAST_LINES` lines of a terminal, with its padding, its strip and
/// its line.
pub fn least(measure: &Measure) -> (f32, f32) {
    let across = LEAST_COLUMNS as f32 * measure.cell.0 + 2. * measure.inset + 2. * LINE;
    let down = LEAST_LINES as f32 * measure.cell.1 + 2. * measure.inset + measure.strip + 2. * LINE;
    (across, down)
}

/// How many letters across and lines down a terminal has that fills a
/// pane's `content`: what its program is told. As the terminal element
/// counts them (`terminal::letters_in`), inside its padding.
// (`cfg_attr(..., allow(dead_code))`: `dry --check` and the tests ask, to
// hold the terminal to it; a browser page has neither.)
#[cfg_attr(all(target_family = "wasm", not(test)), allow(dead_code))]
pub fn terminal(content: Rect, measure: &Measure) -> (usize, usize) {
    crate::terminal::letters_in(content.w - 2. * measure.inset, content.h - 2. * measure.inset, measure.cell.0, measure.cell.1)
}

/// Every pane of `layout` side by side in `room`, and every divider,
/// whether or not each pane is large enough (`fits` says). Edges are on
/// whole px, so two panes meet their gap with no line between.
pub fn side_by_side(layout: &Layout, room: Rect, measure: &Measure) -> (Vec<PaneBox>, Vec<DividerBox>) {
    fn place(node: &Node, room: Rect, measure: &Measure, panes: &mut Vec<PaneBox>, dividers: &mut Vec<DividerBox>, number: &mut usize) {
        let split = match node {
            Node::Pane(_) => return panes.push(pane_box(panes.len(), room, measure)),
            Node::Split(split) => split,
        };
        let along = if split.way == Way::Row { room.w } else { room.h };
        let shared = (along - measure.gap * (split.parts.len() - 1) as f32).max(0.);
        // Where each part ends, of the shared room: the last ends at its end.
        let mut ends = Vec::with_capacity(split.parts.len());
        let mut so_far = 0.;
        for (share, _) in &split.parts {
            so_far += share;
            ends.push((shared * so_far).round().min(shared));
        }
        if let Some(last) = ends.last_mut() {
            *last = shared;
        }
        let part = |at: usize| {
            let from = if at == 0 { 0. } else { ends[at - 1] } + measure.gap * at as f32;
            let size = ends[at] - if at == 0 { 0. } else { ends[at - 1] };
            match split.way {
                Way::Row => Rect { x: room.x + from, w: size, ..room },
                Way::Column => Rect { y: room.y + from, h: size, ..room },
            }
        };
        // Its own dividers first, then those inside each part: the order
        // `moves::dividers` numbers them in.
        for after in 0..split.parts.len() - 1 {
            *number += 1;
            let before = part(after);
            let band = match split.way {
                Way::Row => Rect { x: before.right(), w: measure.gap, ..room },
                Way::Column => Rect { y: before.bottom(), h: measure.gap, ..room },
            };
            dividers.push(DividerBox { number: *number, way: split.way, band, shared });
        }
        for (at, (_, inner)) in split.parts.iter().enumerate() {
            place(inner, part(at), measure, panes, dividers, number);
        }
    }
    let (mut panes, mut dividers) = (Vec::new(), Vec::new());
    place(&layout.root, room, measure, &mut panes, &mut dividers, &mut 0);
    // Numbered as met, going down; listed by number.
    dividers.sort_by_key(|divider| divider.number);
    (panes, dividers)
}

/// Whether every pane of `layout` is at least `least` in `room`.
pub fn fits(layout: &Layout, room: Rect, measure: &Measure) -> bool {
    let (across, down) = least(measure);
    side_by_side(layout, room, measure).0.iter().all(|pane| pane.whole.w >= across && pane.whole.h >= down)
}

/// What is drawn of `layout` in `room`. `folded`: the window is so narrow
/// that its frame has folded a column into the content. One pane is
/// always drawn as it is; more are drawn side by side when each fits and
/// the frame is not folded, and otherwise the focused one alone.
pub fn laid_out(layout: &Layout, room: Rect, measure: &Measure, folded: bool) -> Shown {
    let count = layout.count();
    if count == 1 || (!folded && fits(layout, room, measure)) {
        let (panes, dividers) = side_by_side(layout, room, measure);
        return Shown::Split { panes, dividers };
    }
    let marks = Rect { h: measure.marks.min(room.h), ..room };
    let rest = Rect { y: room.y + marks.h, h: room.h - marks.h, ..room };
    Shown::Alone { pane: pane_box(layout.focus.min(count - 1), rest, measure), marks: Some(marks) }
}

/// What the window last gave the workspace: its room, the sizes it was
/// measured with, and whether the frame was folded. A tool that makes
/// one more pane asks here whether it would fit (`act.rs`); with no
/// window (a call from another program, a test) nothing was seen, and
/// only the layout's own limits hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub room: Rect,
    pub measure: Measure,
    pub folded: bool,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// The drawing says what it was given (`None`: the workspace is not shown).
pub fn see(seen: Option<Seen>) {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner) = seen;
}

/// What the drawing last said.
pub fn seen() -> Option<Seen> {
    *SEEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why `layout`, which has one pane more than what is shown now, cannot
/// be shown in what the window gives; `None` when it can, or when no
/// window has said what it gives. A folded frame shows one pane at a
/// time whatever their number, so nothing is refused there.
pub fn too_small(layout: &Layout, seen: Option<&Seen>) -> Option<String> {
    let seen = seen.filter(|seen| !seen.folded)?;
    if fits(layout, seen.room, &seen.measure) {
        return None;
    }
    let (across, down) = least(&seen.measure);
    Some(format!(
        "There is no room for another pane here: each needs {LEAST_COLUMNS} letters by {LEAST_LINES} lines ({} by {} px), and the workspace is {} by {} px. Make the window larger, or close a pane.",
        across.ceil(),
        down.ceil(),
        seen.room.w.round(),
        seen.room.h.round()
    ))
}

/// How far a divider may be moved of the `by` hundredths asked
/// (`moves::resize`), so that every pane still has its least in what the
/// window gives: all of it, or as much as leaves the panes side by side
/// (in twentieths of what was asked), or 0. A divider dragged or stepped
/// past that would leave a pane too small to draw, and the panes would
/// then be shown one at a time. Nothing is held back while no window has
/// said what it gives, or the panes are not side by side now.
pub fn held_back(layout: &Layout, by: f32, divider: Option<usize>, seen: Option<&Seen>) -> f32 {
    let Some(seen) = seen.filter(|seen| !seen.folded && fits(layout, seen.room, &seen.measure)) else { return by };
    let fits_moved = |by: f32| super::moves::resize(layout, by, divider).is_ok_and(|moved| fits(&moved, seen.room, &seen.measure));
    (1..=20).rev().map(|part| by * part as f32 / 20.).find(|by| fits_moved(*by)).unwrap_or(0.)
}

#[cfg(test)]
mod tests {
    use super::super::moves::{self, Side};
    use super::super::sample;
    use super::*;

    /// Letters 8 by 16 px, a strip of 30, 8 between panes, 8 of padding.
    const MEASURE: Measure = Measure { cell: (8., 16.), strip: 30., gap: 8., inset: 8., marks: 28. };

    fn room(w: f32, h: f32) -> Rect {
        Rect { x: 0., y: 0., w, h }
    }

    #[test]
    fn one_pane_has_the_whole_room_its_strip_on_top_and_its_content_under_it() {
        let (panes, dividers) = side_by_side(&Layout::default(), room(800., 600.), &MEASURE);
        assert!(dividers.is_empty());
        let [pane] = panes.as_slice() else { panic!("{panes:?}") };
        assert_eq!(pane.whole, room(800., 600.));
        assert_eq!(pane.strip, Rect { x: 1., y: 1., w: 798., h: 30. });
        assert_eq!(pane.content, Rect { x: 1., y: 31., w: 798., h: 568. });
        // 798 less 16 of padding is 782 px: 97 letters of 8; 568 less 16 is 552: 34 lines of 16.
        assert_eq!(terminal(pane.content, &MEASURE), (97, 34));
    }

    #[test]
    fn a_split_shares_its_room_less_the_gaps_by_its_parts_shares() {
        let layout = sample(2);
        let (panes, dividers) = side_by_side(&layout, room(1008., 600.), &MEASURE);
        // 1000 px to share: 55 and 45 hundredths, 8 px between.
        assert_eq!(panes.iter().map(|pane| (pane.whole.x, pane.whole.w)).collect::<Vec<_>>(), [(0., 550.), (558., 450.)]);
        assert_eq!(dividers, [DividerBox { number: 1, way: Way::Row, band: Rect { x: 550., y: 0., w: 8., h: 600. }, shared: 1000. }]);
        // Each terminal is told the letters that fit its own pane.
        assert_eq!(panes.iter().map(|pane| terminal(pane.content, &MEASURE)).collect::<Vec<_>>(), [(66, 34), (54, 34)]);
        // Moved by the tool, the divider is where the shares put it.
        let moved = moves::resize(&layout, 5., Some(1)).unwrap();
        assert_eq!(side_by_side(&moved, room(1008., 600.), &MEASURE).1[0].band.x, 600.);
    }

    #[test]
    fn four_panes_tile_the_room_with_no_overlap_and_nothing_left_over() {
        let layout = sample(4);
        let (panes, dividers) = side_by_side(&layout, room(1203., 701.), &MEASURE);
        assert_eq!((panes.len(), dividers.len()), (4, 3));
        assert_eq!(panes.iter().map(|pane| pane.pane).collect::<Vec<_>>(), [0, 1, 2, 3]);
        // The row's divider, then each column's: as `moves::dividers` numbers them.
        assert_eq!(dividers.iter().map(|divider| (divider.number, divider.way)).collect::<Vec<_>>(), [(1, Way::Row), (2, Way::Column), (3, Way::Column)]);
        assert_eq!(moves::dividers(&layout).len(), dividers.len());
        let area: f32 = panes.iter().map(|pane| pane.whole.w * pane.whole.h).sum::<f32>() + dividers.iter().map(|divider| divider.band.w * divider.band.h).sum::<f32>();
        assert_eq!(area, 1203. * 701.);
        for (at, one) in panes.iter().enumerate() {
            // On whole px, inside the room, and clear of every other pane.
            assert_eq!((one.whole.x.fract(), one.whole.y.fract(), one.whole.w.fract(), one.whole.h.fract()), (0., 0., 0., 0.));
            assert!(one.whole.x >= 0. && one.whole.y >= 0. && one.whole.right() <= 1203. && one.whole.bottom() <= 701.);
            for other in &panes[at + 1..] {
                let apart = one.whole.right() <= other.whole.x || other.whole.right() <= one.whole.x || one.whole.bottom() <= other.whole.y || other.whole.bottom() <= one.whole.y;
                assert!(apart, "{one:?} lies over {other:?}");
            }
        }
        // The left column is 60 to 40: 693 px to share.
        assert_eq!((panes[0].whole.h, panes[1].whole.h, panes[1].whole.y), (416., 277., 424.));
    }

    #[test]
    fn the_least_pane_is_twenty_letters_by_four_lines_with_its_strip() {
        // 20 * 8 + 16 + 2 across; 4 * 16 + 16 + 30 + 2 down.
        assert_eq!(least(&MEASURE), (178., 112.));
        let (across, down) = least(&MEASURE);
        let pane = pane_box(0, room(across, down), &MEASURE);
        assert_eq!(terminal(pane.content, &MEASURE), (LEAST_COLUMNS, LEAST_LINES));
    }

    #[test]
    fn panes_are_side_by_side_while_each_fits_and_the_focused_one_is_alone_when_one_does_not() {
        let layout = sample(2);
        // 55 and 45 hundredths of 400 less the gap: 216 and 176 px, and 178 is the least.
        assert!(fits(&layout, room(408., 300.), &MEASURE));
        assert!(!fits(&layout, room(400., 300.), &MEASURE));
        assert!(!fits(&layout, room(408., 111.), &MEASURE));
        assert!(matches!(laid_out(&layout, room(408., 300.), &MEASURE, false), Shown::Split { ref panes, .. } if panes.len() == 2));
        // Too narrow for both: the focused pane (the second), under the marks.
        let alone = laid_out(&layout, room(400., 300.), &MEASURE, false);
        let Shown::Alone { pane, marks: Some(marks) } = alone else { panic!("{alone:?}") };
        assert_eq!((pane.pane, marks), (1, Rect { x: 0., y: 0., w: 400., h: 28. }));
        assert_eq!(pane.whole, Rect { x: 0., y: 28., w: 400., h: 272. });
        // A folded frame shows one at a time however much room there is.
        assert!(matches!(laid_out(&layout, room(2000., 1000.), &MEASURE, true), Shown::Alone { .. }));
        // One pane is drawn as it is, folded or small: there is nothing to switch to.
        for folded in [false, true] {
            let one = laid_out(&sample(1), room(100., 50.), &MEASURE, folded);
            assert!(matches!(one, Shown::Split { ref panes, ref dividers } if panes.len() == 1 && dividers.is_empty()), "{one:?}");
        }
        // Nothing of the layout is lost by being shown alone: it is not changed at all.
        assert_eq!(layout, sample(2));
    }

    #[test]
    fn a_divider_is_held_back_where_a_pane_would_get_smaller_than_the_least() {
        let seen = |w: f32, folded: bool| Seen { room: room(w, 300.), measure: MEASURE, folded };
        let layout = sample(2);
        // 1000 px to share, 55 and 45: the second pane has 450 px, and 178 is the least.
        let wide = seen(1008., false);
        assert_eq!(held_back(&layout, 10., Some(1), Some(&wide)), 10.);
        // 27 hundredths is the most that leaves it 178: asked 40, it gets 26 (13 twentieths).
        let most = held_back(&layout, 40., Some(1), Some(&wide));
        assert_eq!(most, 26.);
        assert!(fits(&moves::resize(&layout, most, Some(1)).unwrap(), wide.room, &MEASURE));
        assert!(!fits(&moves::resize(&layout, 30., Some(1)).unwrap(), wide.room, &MEASURE));
        // The focused pane's own divider, the other way.
        assert_eq!(held_back(&layout, -10., None, Some(&wide)), -10.);
        // No room to give at all: nothing.
        let tight = seen(2. * 178. + 8., false);
        assert_eq!(held_back(&moves::resize(&layout, -5., Some(1)).unwrap(), 5., Some(1), Some(&tight)), 0.);
        // No window, a folded frame, or panes that do not fit as they are: as asked.
        assert_eq!(held_back(&layout, 40., Some(1), None), 40.);
        assert_eq!(held_back(&layout, 40., Some(1), Some(&seen(1008., true))), 40.);
        assert_eq!(held_back(&layout, 40., Some(1), Some(&seen(300., false))), 40.);
    }

    #[test]
    fn one_more_pane_is_refused_where_it_would_leave_a_pane_under_the_least() {
        let seen = |w: f32, h: f32, folded: bool| Seen { room: room(w, h), measure: MEASURE, folded };
        let two = sample(2);
        let three = moves::split(&two, Side::Right).unwrap();
        // The second pane's 45 hundredths, halved: 2 * 178 px and a gap are needed there.
        assert_eq!(too_small(&three, Some(&seen(1200., 600., false))), None);
        let refused = too_small(&three, Some(&seen(700., 600., false))).unwrap();
        assert_eq!(refused, "There is no room for another pane here: each needs 20 letters by 4 lines (178 by 112 px), and the workspace is 700 by 600 px. Make the window larger, or close a pane.");
        // Down instead, there is room.
        assert_eq!(too_small(&moves::split(&two, Side::Down).unwrap(), Some(&seen(700., 600., false))), None);
        // No window has said what it gives, or it shows one pane at a time: nothing to refuse.
        assert_eq!(too_small(&three, None), None);
        assert_eq!(too_small(&three, Some(&seen(300., 200., true))), None);
    }
}
