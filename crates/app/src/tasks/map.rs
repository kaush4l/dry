//! map.rs: the elements `map` with its `place`s, and `beside` (`ui/elements/`). What a place says is laid out by
//! the components in `ui/components/`; here is only where each stands, the lines between them, and the keys.
//!
//! ```text
//!   ┌ who leads ────────────┐ ┃ head            as wide as there is room: three beside each other
//!   └┬──────────────────────┘ ┃──────           one that goes in rounds is two wide, one in parts three
//!    ├──┐      ┌──────┐       ┃ body
//!    │ ┌┴───┐ ┌┴───┐ ┌┴───┐   ┃                 a row is as high as where something is open beside it,
//!    │ └────┘ └────┘ └────┘   ┃──────           so nothing goes up or down for that
//!    └──┐                     ┃ foot
//! ```

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use dry_core::id as token;
use dry_core::ui::{Call, Element, FlowLook, Given, LabelLook, Node, Part, PlaceLook, measure, pane};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, AppContext, AvailableSpace, Bounds, ClickEvent, Div, FocusHandle, Global, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PathBuilder, Pixels, Point, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, px, size};
use gpui_component::resizable::HandleEdge;
use gpui_component::{ActiveTheme, h_flex, v_flex};

use super::signs::{BARS, step};
use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::elements::{gap, measured_px, probe, stack};
use crate::panes;
use crate::text::{self, InStyle as _, style};
use crate::view::{Folded, Probe};

/// How far the places stand in from the line that goes down beside them, and where that is.
const IN: f32 = 20.;
const TRUNK: f32 = 9.;
/// How far above a row its line is, and how much is free there.
const OVER: f32 = 13.;
const ABOVE: f32 = 26.;
/// Where a line meets the top of a place, from its left edge; and how round a corner of it is.
const MEETS: f32 = 17.;
const ROUND: f32 = 6.;
/// The same between the parts of one, and how far their side lines are from its edges.
const FORK: f32 = 11.;
const SIDE: f32 = 9.;
/// How many stand beside each other, and how many parts do.
const COLUMNS: usize = 3;
/// A place narrower than this has two lines for what goes on in it.
const LITTLE: f32 = 230.;
/// The same for the one on top, which says how all of them stand.
const SHORT: f32 = 440.;

/// How wide the page beside what is open is, and how wide it is at its narrowest: what the map lays itself out by.
#[derive(Clone, Copy)]
struct Across {
    now: f32,
    least: f32,
}

impl Global for Across {}

/// How the words of a moment stand where they are drawn (`label.moment`): always as high, whatever they say.
#[derive(Clone, Copy, PartialEq)]
pub enum Moment {
    OneLine,
    /// Two, and one line of them is the lower: it stands at the foot of a place.
    TwoAtFoot,
    /// Two, and one line of them is the upper: other lines stand over it.
    TwoUnder,
}

impl Global for Moment {}

// ── What is open, beside its page ────────────────────────────────────────

/// How wide the content is in a window that has only one column.
fn alone(window: &Window, cx: &App) -> f32 {
    let look = &cx.global::<CurrentLook>().0;
    let around = 2. * (look.size(token::SPACE_MARGIN) + look.size(token::SPACE_INSET_LG));
    (f32::from(crate::view::room(window, cx).0) - around).max(0.)
}

/// Whether the window has only one column: then the page scrolls as one, with what is open in it.
pub fn is_folded(cx: &App) -> bool {
    cx.try_global::<Folded>().is_some_and(|folded| folded.0)
}

pub fn beside(id: &str, holds: &[Part], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let holds: Arc<[Part]> = holds.into();
    if is_folded(cx) {
        let across = alone(window, cx);
        return panes_in(id, &holds, across, None, kept, window, cx);
    }
    let (id, kept) = (id.to_string(), kept.clone());
    // (Laid out once its own place is known, so that no drawing is by the width of the one before.)
    let lay = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        let drawn = panes_in(&id, &holds, bounds.size.width.into(), Some(bounds.size.height), &mut kept.clone(), window, cx);
        let mut drawn = div().size_full().in_style(&style(text::BODY, cx)).child(drawn).into_any_element();
        drawn.prepaint_as_root(bounds.origin, bounds.size.map(AvailableSpace::Definite), window, cx);
        drawn
    };
    let least = measured_px(measure::BESIDE_LOW, cx) * 0.5;
    div().flex_1().min_w_0().min_h(least).child(canvas(lay, |_, mut drawn, window, cx| drawn.paint(window, cx)).size_full()).into_any_element()
}

/// The nodes of the part of this name.
fn of<'a>(holds: &'a [Part], name: &str) -> &'a [Node] {
    holds.iter().find(|part| &*part.words == name).map_or(&[], |part| &part.holds)
}

/// The place that is open, with how near it is looked at.
fn opened(nodes: &[Node]) -> Option<(Call, String)> {
    nodes.iter().find_map(|node| match &node.element {
        Element::Place { open: Some(open), call: Some(call), .. } => Some((call.clone(), open.to_string())),
        Element::Map { holds } => opened(holds),
        _ => None,
    })
}

/// One step back: from the details to what is short, and from there to the map.
fn back(call: &Call, open: &str) -> Call {
    if open == "details" { with(call, "side", "short") } else { Call { tool: call.tool.clone(), with: Arc::from([]) } }
}

/// The same call with this value too.
fn with(call: &Call, name: &str, value: &str) -> Call {
    let more = [(name.into(), Given::Words(value.into()))];
    Call { tool: call.tool.clone(), with: call.with.iter().cloned().chain(more).collect() }
}

/// A column that scrolls by itself, and stays where it was scrolled to.
fn scrolls(id: String, inside: Div, kept: &mut Typed, cx: &mut App) -> impl IntoElement + use<> {
    let whole = cx.try_global::<Probe>().is_some_and(|probe| probe.whole);
    let own = kept.get_or_make(&id, || cx.new(|_| ScrollHandle::new())).read(cx).clone();
    let handle = if whole { ScrollHandle::new() } else { own };
    if whole {
        cx.global_mut::<Probe>().columns.push(handle.clone());
    }
    // (In a page that scrolls itself only what is to be seen of it counts: the gallery has one far down.)
    let held = cx.has_global::<Probe>().then(|| {
        let seen = |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let seen = bounds.intersect(&window.content_mask().bounds);
            if !seen.is_empty() {
                cx.global_mut::<Probe>().holders.push(seen);
            }
        };
        canvas(seen, |_, _, _, _| {}).absolute().inset_0()
    });
    div().id(SharedString::from(id)).relative().flex_1().min_h_0().w_full().overflow_y_scroll().track_scroll(&handle).child(inside.flex_none()).children(held)
}

/// `down`: how high all of it is, where the page and what is open scroll by themselves.
fn panes_in(id: &str, holds: &[Part], across: f32, down: Option<Pixels>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let is_open = !of(holds, "head").is_empty();
    let fitted = down.and_then(|_| panes::fit(across, &[pane::QUESTS_BESIDE], cx)).map(|fitted| fitted[0]);
    let between = f32::from(gap(cx)) * 2.;
    let least = fitted.map_or(across, |fitted| across - fitted.size - between);
    let wide = f32::from(gap(cx)) * 1.5;
    let page = |kept: &mut Typed, window: &mut Window, cx: &mut App| {
        cx.set_global(Across { now: if is_open { least } else { across }, least });
        let page = stack(of(holds, "page"), kept, window, cx);
        cx.remove_global::<Across>();
        page
    };
    let drawn = match (is_open, fitted, down) {
        (false, _, None) => page(kept, window, cx),
        (false, _, Some(_)) => {
            let page = page(kept, window, cx);
            div().size_full().flex().flex_col().child(scrolls(format!("{id}, its page"), page, kept, cx))
        }
        (true, Some(fitted), Some(down)) => {
            let page = page(kept, window, cx);
            let left = v_flex().h_full().w(px(least)).flex_none().child(scrolls(format!("{id}, its page"), page, kept, cx));
            let look = &cx.global::<CurrentLook>().0;
            let (edge, fill, radius) = (cx.theme().border, cx.theme().group_box, px(look.size(token::RADIUS_LG)));
            let open = pane_of(id, holds, Some(down), kept, window, cx);
            let right = v_flex().h_full().w(px(fitted.size)).flex_none().border_1().border_color(edge).rounded(radius).bg(fill).child(open);
            let right = panes::with_own_handle(SharedString::from(format!("{id}, its edge")), fitted, HandleEdge::Leading, right, window, cx);
            h_flex().size_full().items_stretch().justify_between().child(left).child(right)
        }
        (true, _, down) => {
            let trail = stack(of(holds, "trail"), kept, window, cx);
            let open = pane_of(id, holds, down, kept, window, cx);
            match down {
                Some(_) => v_flex().size_full().min_h_0().gap(px(wide)).child(trail.flex_none()).child(div().flex_1().min_h_0().w_full().child(open)),
                None => v_flex().w_full().gap(px(wide)).child(trail).child(open),
            }
        }
    };
    // Escape goes a step back from wherever the keys are in it, but out of a box that is written in: that has its own.
    let open = opened(of(holds, "page"));
    let focus = kept.get_or_make(&format!("{id}, its keys"), || cx.new(|cx| Keys { focus: cx.focus_handle(), open: false }));
    let is_new = std::mem::replace(&mut focus.as_mut(cx).open, is_open) != is_open;
    if is_new && is_open && fitted.is_none() && !cx.has_global::<Probe>() {
        // The place that was pressed is gone.
        let focus = focus.read(cx).focus.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }
    let (focus, pressed) = (focus.read(cx).focus.clone(), kept.clone());
    drawn
        .track_focus(&focus)
        .on_key_down(move |key: &KeyDownEvent, window, cx| {
            if let ("escape", Some((call, open))) = (key.keystroke.key.as_str(), &open) {
                crate::press(back(call, open), &pressed, window, cx);
                cx.stop_propagation();
            }
        })
        .into_any_element()
}

struct Keys {
    focus: FocusHandle,
    open: bool,
}

/// What is open: its head and its foot stay, and its body scrolls between them, where it is high enough for that.
fn pane_of(id: &str, holds: &[Part], down: Option<Pixels>, kept: &mut Typed, window: &mut Window, cx: &mut App) -> Div {
    let inset = px(cx.global::<CurrentLook>().0.size(token::SPACE_INSET_LG));
    let edge = cx.theme().border;
    // (Each that is opened begins at its own top.)
    let which = of(holds, "head").first().map(|node| node.id.to_string()).unwrap_or_default();
    let head = stack(of(holds, "head"), kept, window, cx);
    cx.set_global(Moment::TwoUnder);
    let body = stack(of(holds, "body"), kept, window, cx);
    cx.set_global(Moment::OneLine);
    let foot = of(holds, "foot");
    let foot = (!foot.is_empty()).then(|| stack(foot, kept, window, cx));
    // (Where all of it scrolls as one its box is over what grows: nothing moves that from under a finger.)
    let Some(down) = down else { return v_flex().w_full().min_w_0().gap(gap(cx) * 1.5).child(head).children(foot).child(body) };
    if down < measured_px(measure::BESIDE_LOW, cx) {
        let all = v_flex().w_full().p(inset).gap(gap(cx) * 1.5).child(head).children(foot).child(body);
        return v_flex().size_full().min_h_0().child(scrolls(format!("{id}, {which}"), all, kept, cx));
    }
    let body = body.p(inset);
    v_flex()
        .size_full()
        .min_h_0()
        .child(head.flex_none().px(inset).pt(inset).pb(inset * 0.5).border_b_1().border_color(edge))
        .child(scrolls(format!("{id}, {which}"), body, kept, cx))
        .children(foot.map(|foot| foot.flex_none().px(inset).py(inset * 0.75).border_t_1().border_color(edge)))
}

// ── The map ──────────────────────────────────────────────────────────────

/// One place, as its element has it.
struct Place<'a> {
    node: &'a Node,
    spoken: &'a str,
    key: Option<&'a str>,
    within: Option<&'a str>,
    joins: bool,
    state: &'a str,
    open: Option<&'a str>,
    call: Option<&'a Call>,
    is_top: bool,
    holds: &'a [Node],
}

fn place(node: &Node) -> Option<Place<'_>> {
    let Element::Place { spoken, key, within, joins, state, open, call, look, holds } = &node.element else { return None };
    Some(Place { node, spoken, key: key.as_deref(), within: within.as_deref(), joins: joins.is_some(), state: state.as_deref().unwrap_or_default(), open: open.as_deref(), call: call.as_ref(), is_top: *look == PlaceLook::Top, holds })
}

impl Place<'_> {
    /// It goes round by round.
    fn has_bars(&self) -> bool {
        self.holds.iter().any(|node| matches!(&node.element, Element::Flow { steps, look: FlowLook::Down, .. } if steps.lines().any(|line| BARS.contains(&step(line).0))))
    }
}

/// Where one stands on the map, in px from its top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rect {
    left: f32,
    top: f32,
    wide: f32,
    high: f32,
}

impl Rect {
    fn middle(self) -> (f32, f32) {
        (self.left + self.wide / 2., self.top + self.high / 2.)
    }
}

/// A line on the map: down, across and down again, with round corners.
struct Line {
    points: Vec<(f32, f32)>,
    colour: Hsla,
    thick: f32,
}

/// Which of `rects` is nearest to the one at `from` in this direction, by where they stand: what is off to the side
/// counts twice.
fn nearest(from: usize, way: (f32, f32), rects: &[Rect]) -> Option<usize> {
    let (x, y) = rects.get(from)?.middle();
    let score = |rect: &Rect| {
        let (p, q) = rect.middle();
        let forward = (p - x) * way.0 + (q - y) * way.1;
        let aside = ((p - x) * way.1).abs() + ((q - y) * way.0).abs();
        (forward > 4.).then_some(forward + 2. * aside)
    };
    let found = rects.iter().enumerate().filter(|(at, _)| *at != from).filter_map(|(at, rect)| Some((at, score(rect)?)));
    found.min_by(|one, other| one.1.total_cmp(&other.1)).map(|(at, _)| at)
}

/// Which stand in each row: in the order they come, each in the first row with as many columns free as it takes. So one
/// that comes last moves none that was there.
fn rows(spans: &[usize], columns: usize) -> Vec<Vec<usize>> {
    let mut rows: Vec<(usize, Vec<usize>)> = Vec::new();
    for (at, span) in spans.iter().enumerate() {
        match rows.iter_mut().find(|(taken, _)| taken + span <= columns) {
            Some((taken, row)) => {
                *taken += span;
                row.push(at);
            }
            None => rows.push((*span, vec![at])),
        }
    }
    rows.into_iter().map(|(_, row)| row).collect()
}

/// Where each of a row stands, from `left`, over `wide`: a column of `columns`, or all of it where it is the only row.
fn columns(row: &[usize], spans: &[usize], columns: usize, is_only: bool, (left, wide, between): (f32, f32, f32)) -> Vec<(f32, f32)> {
    let count = if is_only { row.iter().map(|at| spans[*at]).sum() } else { columns };
    let one = (wide - between * (count as f32 - 1.)) / count as f32;
    let mut taken = 0.;
    row.iter().map(|at| {
        let span = spans[*at] as f32;
        let from = left + taken * (one + between);
        taken += span;
        (from, one * span + between * (span - 1.))
    }).collect()
}

/// The box of a place, and what is in it: the last line, of the moment, stands at its foot.
fn inside(one: &Place, high: Option<f32>, is_narrow: bool, kept: &mut Typed, window: &mut Window, cx: &mut App) -> Div {
    cx.set_global(match (is_narrow, one.is_top) {
        (false, _) => Moment::OneLine,
        (true, true) => Moment::TwoUnder,
        (true, false) => Moment::TwoAtFoot,
    });
    let inset = px(cx.global::<CurrentLook>().0.size(token::SPACE_INSET_MD));
    let within = gap(cx);
    let ends = one.holds.last().is_some_and(|last| matches!(&last.element, Element::Label { look: LabelLook::Moment, .. }));
    let (above, foot) = one.holds.split_at(one.holds.len() - usize::from(ends));
    let above = stack(above, kept, window, cx).gap(within * 0.75);
    let foot = (!foot.is_empty()).then(|| stack(foot, kept, window, cx).mt_auto());
    cx.set_global(Moment::OneLine);
    v_flex().w_full().p(inset).gap(within * 0.75).when_some(high, |all, high| all.h(px(high))).child(above).children(foot)
}

/// How high a place is where it is this wide.
fn high(one: &Place, wide: f32, is_narrow: bool, kept: &mut Typed, window: &mut Window, cx: &mut App) -> f32 {
    let drawn = inside(one, None, is_narrow, kept, window, cx).in_style(&style(text::BODY, cx));
    let mut drawn = div().w(px(wide)).child(drawn).into_any_element();
    let took = drawn.layout_as_root(size(AvailableSpace::Definite(px(wide)), AvailableSpace::MinContent), window, cx);
    f32::from(took.height).ceil() + 2.
}

/// How wide a place is that is only as wide as what is in it.
fn long(one: &Place, kept: &mut Typed, window: &mut Window, cx: &mut App) -> f32 {
    let inset = px(cx.global::<CurrentLook>().0.size(token::SPACE_INSET_MD));
    let drawn = crate::elements::inside(one.holds, kept, window, cx);
    let mut drawn = h_flex().px(inset).in_style(&style(text::BODY, cx)).children(drawn).into_any_element();
    f32::from(drawn.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MinContent), window, cx).width).ceil() + 4.
}

/// Every place with where it stands and whether it is narrow, and the lines of the map.
struct Laid<'a> {
    places: Vec<(Place<'a>, Rect, bool)>,
    lines: Vec<Line>,
    dots: Vec<(f32, f32, Hsla)>,
    high: f32,
}

/// The colours of the lines.
struct Colours {
    line: Hsla,
    now: Hsla,
    you: Hsla,
}

impl Colours {
    fn of(&self, state: &str) -> Option<Hsla> {
        match state {
            "working" => Some(self.now),
            "needs-you" => Some(self.you),
            _ => None,
        }
    }
}

fn lay<'a>(holds: &'a [Node], across: Across, kept: &mut Typed, window: &mut Window, cx: &mut App) -> Laid<'a> {
    let (tops, all): (Vec<Place>, Vec<Place>) = holds.iter().filter_map(place).partition(|one| one.is_top);
    let (parts, ones): (Vec<Place>, Vec<Place>) = all.into_iter().partition(|one| one.within.is_some());
    let look = &cx.global::<CurrentLook>().0;
    let inset = look.size(token::SPACE_INSET_MD);
    let line = hsla(look.color(token::COLOR_TEXT_SECONDARY)).opacity(0.75);
    let colours = Colours { line, now: hsla(look.color(token::COLOR_GLOW)), you: hsla(look.color(token::COLOR_WARNING)) };
    let between = f32::from(gap(cx)) * 1.5;
    let count = if across.least < f32::from(measured_px(measure::MAP_FOLDS, cx)) { 1 } else { COLUMNS };
    let mut laid = Laid { places: Vec::new(), lines: Vec::new(), dots: Vec::new(), high: 0. };
    let mut top = 0.;
    for one in tops {
        let is_narrow = across.least < SHORT;
        let tall = high(&one, across.now, is_narrow, kept, window, cx).max(high(&one, across.least, is_narrow, kept, window, cx));
        laid.places.push((one, Rect { left: 0., top, wide: across.now, high: tall }, is_narrow));
        top += tall;
    }
    let trunk = top - 4.;
    let of = |key: Option<&str>| parts.iter().filter(|part| key.is_some() && part.within == key && !part.joins).count();
    let spans: Vec<usize> = ones.iter().map(|one| if of(one.key) > 0 { COLUMNS } else { 1 + usize::from(one.has_bars()) }.min(count)).collect();
    let rows = rows(&spans, count);
    let is_only = rows.len() == 1;
    let mut ones: Vec<Option<Place>> = ones.into_iter().map(Some).collect();
    let mut parts: Vec<Option<Place>> = parts.into_iter().map(Some).collect();
    for row in &rows {
        top += ABOVE;
        let at = |wide: f32| columns(row, &spans, count, is_only, (IN, wide - IN, between));
        let (now, least) = (at(across.now), at(across.least));
        let first = laid.places.len();
        let mut tall: f32 = 0.;
        for (index, ((left, wide), (_, narrow))) in row.iter().zip(now.into_iter().zip(least)) {
            let one = ones[*index].take().expect("each is in one row");
            let is_narrow = narrow < LITTLE;
            let own = high(&one, narrow, is_narrow, kept, window, cx);
            let key = one.key.map(str::to_string);
            let state = one.state.to_string();
            laid.places.push((one, Rect { left, top, wide, high: own }, is_narrow));
            let its: Vec<Place> = parts.iter_mut().filter(|part| key.is_some() && part.as_ref().is_some_and(|part| part.within == key.as_deref())).filter_map(Option::take).collect();
            let own = if its.is_empty() { own } else { laid.parts(its, (left, top + own - inset * 0.5, wide, narrow, inset), &colours, between, kept, window, cx) - top };
            tall = tall.max(own);
            // Down beside them all, and to this one.
            let (over, x) = (top - OVER, left + MEETS);
            let way = vec![(TRUNK, trunk), (TRUNK, over), (x, over), (x, top)];
            // (The one to who needs the person is over the others, all the way.)
            match (colours.of(&state), state == "needs-you") {
                (Some(colour), true) => laid.lines.push(Line { points: way, colour, thick: 2. }),
                (colour, _) => {
                    laid.lines.insert(0, Line { points: way, colour: colours.line, thick: 1.3 });
                    laid.lines.extend(colour.map(|colour| Line { points: vec![(x, over + ROUND), (x, top)], colour, thick: 2. }));
                }
            }
            laid.dots.extend(colours.of(&state).map(|colour| (x, top, colour)));
        }
        // Each of a row is as high as the highest.
        laid.places[first..].iter_mut().filter(|(one, ..)| one.within.is_none()).for_each(|(_, rect, _)| rect.high = tall);
        top += tall;
    }
    laid.high = top + 4.;
    laid
}

impl<'a> Laid<'a> {
    /// The parts of one, under its own words, which end at `top`; and where all of it ends.
    #[allow(clippy::too_many_arguments)]
    fn parts(&mut self, its: Vec<Place<'a>>, (left, top, wide, narrow, inset): (f32, f32, f32, f32, f32), colours: &Colours, between: f32, kept: &mut Typed, window: &mut Window, cx: &mut App) -> f32 {
        let (joins, its): (Vec<Place>, Vec<Place>) = its.into_iter().partition(|one| one.joins);
        let across = if narrow < f32::from(measured_px(measure::MAP_PARTS, cx)) { 1 } else { COLUMNS };
        let many = its.len() > across;
        let sides = if many { SIDE + 2. * ROUND } else { inset };
        let spans = vec![1; its.len()];
        let rows = rows(&spans, across);
        let (from, title) = (left + MEETS, top);
        let mut y = top;
        let mut its: Vec<Option<Place>> = its.into_iter().map(Some).collect();
        let line = |points: Vec<(f32, f32)>| Line { points, colour: colours.line, thick: 1.3 };
        let (mut over, mut under, mut first_under) = (0., 0., 0.);
        for (number, row) in rows.iter().enumerate() {
            y += FORK * 2.;
            let at = |wide: f32| columns(row, &spans, across, !many, (left + sides, wide - sides * 2., between));
            let (now, least) = (at(wide), at(narrow));
            let first = self.places.len();
            let mut tall: f32 = 0.;
            for (index, ((x, wide), (_, narrow))) in row.iter().zip(now.into_iter().zip(least)) {
                let one = its[*index].take().expect("each is in one row");
                let is_narrow = narrow < LITTLE;
                tall = tall.max(high(&one, narrow, is_narrow, kept, window, cx));
                self.places.push((one, Rect { left: x, top: y, wide, high: 0. }, is_narrow));
            }
            let above = y - FORK;
            under = y + tall + FORK;
            if number == 0 {
                (over, first_under) = (above, under);
                self.lines.push(line(vec![(from, title), (from, above)]));
            }
            let middles: Vec<(f32, String)> = self.places[first..].iter_mut().map(|(one, rect, _)| {
                rect.high = tall;
                (rect.left + rect.wide / 2., one.state.to_string())
            }).collect();
            let (begins, ends) = (middles[0].0, middles[middles.len() - 1].0);
            let left_end = if many { left + SIDE } else { from.min(begins) };
            self.lines.push(line(vec![(left_end, above), (ends.max(from), above)]));
            self.lines.push(line(vec![(begins, under), (if many { left + wide - SIDE } else { ends }, under)]));
            for (x, state) in middles {
                self.lines.push(line(vec![(x, above), (x, y)]));
                self.lines.push(line(vec![(x, y + tall), (x, under)]));
                if let Some(colour) = colours.of(&state) {
                    self.lines.push(Line { points: vec![(x, above), (x, y)], colour, thick: 2. });
                    self.dots.push((x, y, colour));
                }
            }
            y += tall + FORK;
        }
        if many {
            let last_over = self.places.last().map_or(over, |(_, rect, _)| rect.top - FORK);
            self.lines.push(line(vec![(left + SIDE, over), (left + SIDE, last_over)]));
            self.lines.push(line(vec![(left + wide - SIDE, first_under), (left + wide - SIDE, under)]));
        }
        for one in joins {
            y += FORK;
            let least = narrow - sides * 2.;
            let tall = high(&one, least, false, kept, window, cx);
            let now = long(&one, kept, window, cx).min(least);
            let x = left + wide / 2.;
            self.lines.push(line(vec![(x, under), (x, y)]));
            let state = one.state.to_string();
            self.places.push((one, Rect { left: x - now / 2., top: y, wide: now, high: tall }, false));
            if let Some(colour) = colours.of(&state) {
                self.lines.push(Line { points: vec![(x, under), (x, y)], colour, thick: 2. });
                self.dots.push((x, y, colour));
            }
            y += tall;
        }
        y + inset
    }
}

pub fn map(id: &str, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let across = cx.try_global::<Across>().copied().unwrap_or_else(|| {
        // (Alone on a page, in a card there.)
        let across = (alone(window, cx) - 48.).min(if is_folded(cx) { 480. } else { 260. });
        Across { now: across, least: across }
    });
    let laid = lay(holds, across, kept, window, cx);
    // Who can be gone to by the arrows: all but one that opens nothing.
    let goes: Vec<(FocusHandle, Rect, Call)> = laid.places.iter().filter_map(|(one, rect, _)| {
        let focus = kept.get_or_make(&format!("{}, its keys", one.node.id), || cx.new(|cx| cx.focus_handle())).read(cx).clone();
        Some((focus, *rect, one.call?.clone()))
    }).collect();
    let goes = Rc::new(goes);
    let is_open = laid.places.iter().any(|(one, ..)| one.open.is_some());
    let mut drawn: Vec<AnyElement> = Vec::new();
    for (one, rect, is_narrow) in &laid.places {
        drawn.push(boxed(one, *rect, *is_narrow, &goes, is_open, kept, window, cx));
    }
    let Laid { lines, dots, high, .. } = laid;
    let under = canvas(|_, _, _| (), move |bounds, _, window, _| lines.iter().for_each(|line| paint(line, bounds.origin, window)));
    let over = canvas(|_, _, _| (), move |bounds, _, window, _| {
        for (x, y, colour) in &dots {
            let dot = Bounds::new(bounds.origin + point(px(x - 3.2), px(y - 3.2)), size(px(6.4), px(6.4)));
            window.paint_quad(gpui::fill(dot, *colour).corner_radii(px(3.2)));
        }
    });
    div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .w(px(across.now))
        .h(px(high))
        .flex_none()
        .child(under.absolute().inset_0())
        .children(drawn)
        .child(over.absolute().inset_0())
        .into_any_element()
}

/// The box of a place where it stands. A press opens it, and so does Enter; pressed again, it is gone nearer to.
#[allow(clippy::too_many_arguments)]
fn boxed(one: &Place, rect: Rect, is_narrow: bool, goes: &Rc<Vec<(FocusHandle, Rect, Call)>>, is_open: bool, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let radius = px(look.size(token::RADIUS_MD));
    let quiet = hsla(look.color(token::COLOR_TEXT_SECONDARY));
    let (edge, is_thick) = match (one.open.is_some(), one.state) {
        (true, _) => (hsla(look.color(token::COLOR_TEXT_PRIMARY)), true),
        (_, "needs-you") => (hsla(look.color(token::COLOR_WARNING)), true),
        _ if one.within.is_some() => (quiet.opacity(0.5), false),
        _ => (cx.theme().border, false),
    };
    let (fill, ring, hover) = (cx.theme().group_box, hsla(look.color(token::COLOR_ACCENT)), cx.theme().muted);
    let is_part = one.within.is_some();
    let content = inside(one, Some(rect.high - 2.), is_narrow, kept, window, cx);
    let place = div()
        .id(SharedString::from(one.node.id.to_string()))
        .absolute()
        .left(px(rect.left))
        .top(px(rect.top))
        .w(px(rect.wide))
        .h(px(rect.high))
        .rounded(radius)
        .overflow_hidden()
        .bg(fill)
        .border_1()
        .border_color(edge)
        .when(is_part && !is_thick, |place| place.border_dashed())
        .child(content)
        // (Drawn inside the first line, so that nothing in it moves for it.)
        .when(is_thick, |place| place.child(div().absolute().inset_0().rounded(radius - px(1.)).border_1().border_color(edge)))
        .children(probe(format!("{} (place)", one.node.id), cx))
        .aria_label(one.spoken.to_string());
    let Some(call) = one.call.cloned() else { return place.role(Role::Group).into_any_element() };
    let at = goes.iter().position(|(_, known, _)| *known == rect).unwrap_or_default();
    let focus = goes[at].0.clone();
    // Pressed once more, the one that is open is gone nearer to.
    let nearer = if one.open == Some("short") { with(&call, "side", "details") } else { call };
    let (goes, own, press) = (goes.clone(), focus.clone(), Rc::new(RefCell::new(kept.clone())));
    let (by_key, pressed) = (nearer.clone(), press.clone());
    place
        .role(Role::Button)
        .track_focus(&focus)
        .tab_index(0)
        .cursor_pointer()
        .hover(|place| place.bg(hover.opacity(0.6)))
        .focus_visible(move |place| place.border_color(ring))
        .on_key_down(move |key: &KeyDownEvent, window, cx| {
            // (A button in it has its own keys.)
            if !own.is_focused(window) || key.keystroke.modifiers.modified() {
                return;
            }
            let way = match key.keystroke.key.as_str() {
                "enter" | "space" => {
                    cx.stop_propagation();
                    return crate::press(by_key.clone(), &pressed.borrow(), window, cx);
                }
                "left" => (-1., 0.),
                "right" => (1., 0.),
                "up" => (0., -1.),
                "down" => (0., 1.),
                _ => return,
            };
            let rects: Vec<Rect> = goes.iter().map(|(_, rect, _)| *rect).collect();
            if let Some(next) = nearest(at, way, &rects) {
                let (focus, _, call) = &goes[next];
                window.focus(focus, cx);
                if is_open {
                    crate::press(call.clone(), &pressed.borrow(), window, cx);
                }
            }
            cx.stop_propagation();
        })
        .on_click(move |click: &ClickEvent, window, cx| {
            // (By the keys it is pressed above.)
            if matches!(click, ClickEvent::Mouse(_)) {
                crate::press(nearer.clone(), &press.borrow(), window, cx);
            }
        })
        .into_any_element()
}

fn paint(line: &Line, from: Point<Pixels>, window: &mut Window) {
    let at = |(x, y): (f32, f32)| from + point(px(x), px(y));
    let mut path = PathBuilder::stroke(px(line.thick));
    path.move_to(at(line.points[0]));
    for corner in line.points.windows(3) {
        let [before, here, after] = [corner[0], corner[1], corner[2]];
        let towards = |to: (f32, f32)| {
            let (x, y) = (to.0 - here.0, to.1 - here.1);
            let far = x.hypot(y).max(f32::EPSILON);
            let by = ROUND.min(far / 2.) / far;
            (here.0 + x * by, here.1 + y * by)
        };
        path.line_to(at(towards(before)));
        path.curve_to(at(towards(after)), at(here));
    }
    path.line_to(at(line.points[line.points.len() - 1]));
    if let Ok(path) = path.build() {
        window.paint_path(path, line.colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_stands_in_the_first_row_with_room_for_it_and_an_only_row_takes_all_the_room() {
        assert_eq!(rows(&[1, 2, 3, 1, 1, 1, 1], 3), vec![vec![0, 1], vec![2], vec![3, 4, 5], vec![6]]);
        // What is free in a row is taken by the next that fits, and those before stay where they are.
        assert_eq!(rows(&[1, 3, 2, 1], 3), vec![vec![0, 2], vec![1], vec![3]]);
        assert_eq!(rows(&[1, 3, 2, 1, 2], 3), vec![vec![0, 2], vec![1], vec![3, 4]]);
        assert_eq!(columns(&[0, 1], &[1, 2], 3, false, (0., 320., 10.)), vec![(0., 100.), (110., 210.)]);
        assert_eq!(columns(&[0, 1], &[1, 1], 3, true, (0., 210., 10.)), vec![(0., 100.), (110., 100.)]);
        assert_eq!(columns(&[0, 1], &[1, 1], 3, false, (0., 320., 10.)), vec![(0., 100.), (110., 100.)]);
    }

    #[test]
    fn an_arrow_goes_to_the_nearest_in_its_direction_by_where_they_stand() {
        let at = |left: f32, top: f32| Rect { left, top, wide: 100., high: 50. };
        let rects = [Rect { left: 0., top: 0., wide: 320., high: 40. }, at(0., 60.), at(110., 60.), at(220., 60.), at(0., 120.)];
        assert_eq!(nearest(1, (1., 0.), &rects), Some(2));
        assert_eq!(nearest(2, (0., 1.), &rects), Some(4));
        assert_eq!(nearest(0, (0., 1.), &rects), Some(2));
        assert_eq!(nearest(3, (1., 0.), &rects), None);
        assert_eq!(nearest(4, (0., -1.), &rects), Some(1));
    }
}
