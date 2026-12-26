//! map.rs: the elements `map` with its `place`s, and `beside` (`ui/elements/`). Here is where each place stands, the
//! lines between them, and the keys.
//!
//! ```text
//!              (o)               ┃ head         a tree, where all fit beside each other
//!            the shop            ┃──────
//!          ┌────┴────┐           ┃ body         (o) the shop       else, and on a phone, a line for each
//!         (o)       (o)          ┃               ├ (o) the cart
//!       the cart  the till       ┃──────         │  └ (v) its page
//!      (v) made   ( ) to come    ┃ foot         └ (o) the till
//! ```
//!
//! All is laid out by the width there is with something open beside it, so nothing goes up or down for that.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use dry_core::id as token;
use dry_core::ui::{Call, Element, Given, Node, Part, measure, pane};
use gpui::{AnyElement, App, AppContext, AvailableSpace, Bounds, ClickEvent, Div, FocusHandle, Global, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, PathBuilder, Pixels, Point, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, px, size};
use gpui_component::resizable::HandleEdge;
use gpui_component::{ActiveTheme, h_flex, v_flex};

use super::signs;
use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::elements::{body, gap, measured_px, probe, stack, width_of};
use crate::panes;
use crate::text::{self, InStyle as _, style};
use crate::view::{Folded, Probe};

/// How much is free between a place and those that come from it, where the lines are; and between two beside each other.
const DOWN: f32 = 40.;
const APART: f32 = 12.;
/// How much is free at each side of the tree, where there is room: a line that goes past all of a row stands there. Where
/// there is none it goes down the very edge.
const BESIDE: f32 = APART / 2. + 1.;
/// How wide a place is at the most, and the one that all come from.
const WIDEST: f32 = 250.;
const TOP_WIDEST: f32 = 460.;
/// In a list: how far further in each stands than the one it came from, and how much is free between two.
const IN: f32 = 22.;
const BETWEEN: f32 = 2.;

/// How wide the page beside what is open is, and how wide it is at its narrowest: what the map lays itself out by.
#[derive(Clone, Copy)]
struct Across {
    now: f32,
    least: f32,
}

impl Global for Across {}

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

/// Where one step back from what is open on the page leads.
fn opened(nodes: &[Node]) -> Option<Call> {
    nodes.iter().find_map(|node| match &node.element {
        Element::Place { open: Some(open), call: Some(call), .. } | Element::Pick { open: Some(open), call: Some(call), .. } => Some(back(call, open)),
        Element::Map { holds } | Element::Row { holds } => opened(holds),
        _ => None,
    })
}

/// From what lies deeper to the page `open` names, from somebody who works to all of it, and from there to the map.
fn back(call: &Call, open: &str) -> Call {
    if open != "yes" {
        return with(call, "page", open);
    }
    // (What the place has no value for is there with no words, and the page it opens is no step of its own.)
    let mut given: Vec<_> = call.with.iter().filter(|(name, given)| &**name != "page" && !matches!(given, Given::Words(words) if words.is_empty())).cloned().collect();
    given.pop();
    Call { tool: call.tool.clone(), with: given.into() }
}

/// The same call with this value too.
fn with(call: &Call, name: &str, value: &str) -> Call {
    let more = [(name.into(), Given::Words(value.into()))];
    Call { tool: call.tool.clone(), with: call.with.iter().cloned().chain(more).collect() }
}

/// A column that scrolls by itself, and stays where it was scrolled to.
fn scrolls(id: String, inside: Div, kept: &mut Typed, cx: &mut App) -> impl IntoElement + use<> {
    scrolls_with(id, inside, None, kept, cx)
}

/// `log`: how many lines it has, of one that begins at its end, and stays there while more comes, until it is scrolled away.
fn scrolls_with(id: String, inside: Div, log: Option<usize>, kept: &mut Typed, cx: &mut App) -> impl IntoElement + use<> {
    let whole = cx.try_global::<Probe>().is_some_and(|probe| probe.whole);
    let own = kept.get_or_make(&id, || cx.new(|_| ScrollHandle::new())).read(cx).clone();
    let handle = if whole { ScrollHandle::new() } else { own };
    if whole {
        cx.global_mut::<Probe>().columns.push(handle.clone());
    } else if let Some(count) = log {
        let had = kept.get_or_make(&format!("{id}, its lines"), || cx.new(|_| 0usize));
        let before = had.update(cx, |had, _| std::mem::replace(had, count));
        let is_at_end = -handle.offset().y + px(24.) >= handle.max_offset().y;
        if before == 0 || count > before && is_at_end {
            handle.scroll_to_bottom();
        }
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
            if let ("escape", Some(call)) = (key.keystroke.key.as_str(), &open) {
                crate::press(call.clone(), &pressed, window, cx);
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
    let log = of(holds, "log");
    let body = stack(if log.is_empty() { of(holds, "body") } else { log }, kept, window, cx);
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
        .child(scrolls_with(format!("{id}, {which}{}", if log.is_empty() { "" } else { ", its log" }), body, Some(log.len()).filter(|lines| *lines > 0), kept, cx))
        .children(foot.map(|foot| foot.flex_none().px(inset).py(inset * 0.75).border_t_1().border_color(edge)))
}

// ── The map ──────────────────────────────────────────────────────────────

/// One place, as its element has it.
struct Place<'a> {
    node: &'a Node,
    spoken: &'a str,
    name: &'a str,
    about: Option<&'a str>,
    foot: Option<&'a str>,
    sign: &'a str,
    key: &'a str,
    within: Option<&'a str>,
    after: Vec<&'a str>,
    state: &'a str,
    is_open: bool,
    call: Option<&'a Call>,
}

fn place(node: &Node) -> Option<Place<'_>> {
    let Element::Place { spoken, name, about, foot, sign, key, within, after, state, open, call } = &node.element else { return None };
    Some(Place {
        node,
        spoken,
        name,
        about: about.as_deref(),
        foot: foot.as_deref(),
        sign: sign.as_deref().unwrap_or("next"),
        key: key.as_deref().unwrap_or_default(),
        within: within.as_deref(),
        after: after.as_deref().unwrap_or_default().split_whitespace().collect(),
        state: state.as_deref().unwrap_or_default(),
        is_open: open.is_some(),
        call: call.as_ref(),
    })
}

/// How one is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    /// The one that all come from, in the middle of the tree.
    Top,
    /// In the tree, with its sign over its name.
    Tree,
    /// With its sign before its name: under the tree, and in a list.
    Line,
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

/// A line on the map. In a tree it goes down in soft bends, in a list down and then across.
#[derive(Debug, PartialEq)]
struct Line {
    from: (f32, f32),
    to: (f32, f32),
    /// Where it goes straight down past a row of others: across, from, to.
    past: Vec<(f32, f32, f32)>,
    is_bent: bool,
    state: String,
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

/// Who comes from whom, by their places in the order they were given.
struct Tree {
    /// Of each, those that come from it, in rows: whoever waits for another of them stands in a row under that one's.
    rows: Vec<Vec<Vec<usize>>>,
    /// The first that comes from nobody.
    top: usize,
}

impl Tree {
    fn of(places: &[Place]) -> Tree {
        let top = places.iter().position(|one| one.within.is_none()).unwrap_or_default();
        let rows = places.iter().enumerate().map(|(at, one)| {
            // (One that names nobody who is there comes from the top.)
            let is_its = |other: &Place| match other.within {
                Some(within) if places.iter().any(|one| one.key == within) => within == one.key,
                _ => at == top,
            };
            let mut left: Vec<usize> = (0..places.len()).filter(|other| *other != at && *other != top && !one.key.is_empty() && is_its(&places[*other])).collect();
            let mut rows: Vec<Vec<usize>> = Vec::new();
            while !left.is_empty() {
                let waits = |other: &usize| left.iter().any(|before| before != other && places[*other].after.contains(&places[*before].key));
                let (later, now): (Vec<usize>, Vec<usize>) = left.iter().partition(|other| waits(other));
                // (Two that wait for each other go at once.)
                let (now, later) = if now.is_empty() { (later, now) } else { (now, later) };
                rows.push(now);
                left = later;
            }
            rows
        }).collect();
        Tree { rows, top }
    }

    /// How wide it is with all that comes from it, where a place is so wide.
    fn wide(&self, at: usize, place: f32) -> f32 {
        let row = |row: &Vec<usize>| row.iter().map(|one| self.wide(*one, place)).sum::<f32>() + APART * (row.len() as f32 - 1.);
        self.rows[at].iter().map(row).fold(place, f32::max)
    }

    /// Those from the top that nothing comes from, and that nobody is at: they can stand under the tree.
    fn apart(&self, places: &[Place]) -> Vec<usize> {
        self.rows[self.top].iter().flatten().copied().filter(|at| self.rows[*at].is_empty() && places[*at].state.is_empty()).collect()
    }

    /// Whether this one waits for that one, or for one that does.
    fn waits(places: &[Place], one: usize, before: usize, seen: &mut Vec<usize>) -> bool {
        if seen.contains(&one) {
            return false; // two that wait for each other
        }
        seen.push(one);
        let of = |key: &&str| places.iter().position(|place| place.key == *key);
        places[one].after.iter().filter_map(of).any(|other| other == before || Tree::waits(places, other, before, seen))
    }

    /// Without these.
    fn without(mut self, gone: &[usize]) -> Tree {
        self.rows.iter_mut().for_each(|rows| {
            rows.iter_mut().for_each(|row| row.retain(|at| !gone.contains(at)));
            rows.retain(|row| !row.is_empty());
        });
        self
    }

    /// Each with how deep it stands, one after the other as they are read.
    fn read(&self, at: usize, deep: usize, into: &mut Vec<(usize, usize)>) {
        into.push((at, deep));
        self.rows[at].iter().flatten().for_each(|one| self.read(*one, deep + 1, into));
    }
}

/// What is in a place.
fn inside(one: &Place, form: Form, cx: &App) -> Div {
    let look = &cx.global::<CurrentLook>().0;
    let quiet = hsla(look.color(token::COLOR_TEXT_SECONDARY));
    let now = match one.state {
        "working" => hsla(look.color(token::COLOR_GLOW)),
        "needs-you" => hsla(look.color(token::COLOR_WARNING)),
        _ => quiet,
    };
    let (name, note) = (style(text::LABEL, cx), style(text::NOTE, cx));
    let mark = signs::sign(one.sign, cx);
    // (What goes on is as high whatever it says, and is there as long as somebody is at it.)
    let about = one.about.map(|about| div().w_full().min_w_0().truncate().in_style(&style(text::NOTE_CODE, cx)).text_color(now).child(about.to_string()));
    let foot = |of: Div| one.foot.map(|foot| of.min_w_0().truncate().in_style(&note).text_color(quiet).child(foot.to_string()));
    if form == Form::Line {
        let is_quiet = one.about.is_none() && one.state.is_empty();
        let named = div().flex_1().min_w(px(signs::LEAST)).line_clamp(2).text_ellipsis().in_style(&if is_quiet { style(text::SMALL, cx) } else { name }).child(one.name.to_string());
        let foot = foot(div().flex_none().max_w_full());
        let words = v_flex().flex_1().min_w_0().child(h_flex().w_full().min_w_0().flex_wrap().items_baseline().gap_x(px(10.)).child(named).children(foot)).children(about);
        return h_flex().w_full().items_start().gap(px(9.)).px(px(6.)).py(px(4.)).child(div().pt(px(3.)).child(mark)).child(words);
    }
    let named = div().max_w_full().text_center().line_clamp(2).text_ellipsis().in_style(&if form == Form::Top { style(text::HEADING, cx) } else { name }).child(one.name.to_string());
    v_flex().w_full().items_center().gap(px(3.)).px(px(8.)).py(px(7.)).child(mark).child(named.pt(px(3.))).children(about.map(|about| about.text_center())).children(foot(div().w_full().text_center()))
}

/// How high a place is where it is this wide.
fn high(one: &Place, form: Form, wide: f32, window: &mut Window, cx: &mut App) -> f32 {
    let drawn = inside(one, form, cx).in_style(&style(text::BODY, cx));
    let mut drawn = div().w(px(wide)).child(drawn).into_any_element();
    let took = drawn.layout_as_root(size(AvailableSpace::Definite(px(wide)), AvailableSpace::MinContent), window, cx);
    f32::from(took.height).ceil() + 2.
}

/// Every place with where it stands, and the lines of the map.
struct Laid {
    rects: Vec<(usize, Form, Rect)>,
    lines: Vec<Line>,
    high: f32,
}

/// The tree, as it is laid out.
struct Lays<'a, 'b> {
    places: &'b [Place<'a>],
    tree: &'b Tree,
    /// How wide a place is at the least, and how high one is that is so wide.
    place: f32,
    high: &'b mut dyn FnMut(&Place, Form, f32) -> f32,
    /// How wide all of it is.
    wide: f32,
    laid: Laid,
}

/// A row, as it was laid out: from where to where each in it stands across with all that comes from it, and down.
struct Row {
    ones: Vec<(usize, f32, f32)>,
    top: f32,
    end: f32,
}

impl Row {
    /// Where a line goes down past it without going through anything, nearest to `x`, on a map so wide.
    fn free(&self, x: f32, wide: f32) -> f32 {
        let is_free = |x: f32| self.ones.iter().all(|(_, from, to)| x <= *from + 1. || x >= *to - 1.);
        let (first, last) = (self.ones.iter().map(|one| one.1).fold(f32::MAX, f32::min), self.ones.iter().map(|one| one.2).fold(f32::MIN, f32::max));
        let between = self.ones.windows(2).map(|two| (two[0].2 + two[1].1) / 2.);
        let ways = between.chain([x, (first - APART / 2.).max(1.), (last + APART / 2.).min(wide - 1.)]).filter(|x| is_free(*x));
        ways.min_by(|one, other| (one - x).abs().total_cmp(&(other - x).abs())).unwrap_or(x)
    }
}

fn lay(places: &[Place], across: Across, window: &mut Window, cx: &mut App) -> Laid {
    let place = f32::from(measured_px(measure::MAP_PLACE, cx));
    let laid = Laid { rects: Vec::new(), lines: Vec::new(), high: 0. };
    if places.is_empty() {
        return laid;
    }
    let tree = Tree::of(places);
    let is_folded = across.least < f32::from(measured_px(measure::MAP_FOLDS, cx));
    let fits = |tree: &Tree| !is_folded && tree.wide(tree.top, place) <= across.least;
    let (tree, apart) = if fits(&tree) {
        (tree, Vec::new())
    } else {
        let apart = tree.apart(places);
        let less = Tree::of(places).without(&apart);
        // (With nothing left in it, the tree would say nothing.)
        if !fits(&less) || less.rows[less.top].is_empty() {
            return list(places, &tree, across, window, cx);
        }
        (less, apart)
    };
    let mut measured = |one: &Place, form: Form, wide: f32| high(one, form, wide, window, cx);
    let mut lays = Lays { places, tree: &tree, place, high: &mut measured, wide: across.now, laid };
    let bottom = lays.all(across);
    let mut laid = lays.laid;
    laid.high = rows_under(places, &apart, bottom, across, &mut laid.rects, window, cx) + 6.;
    laid
}

impl Lays<'_, '_> {
    fn all(&mut self, across: Across) -> f32 {
        let beside = ((across.least - self.tree.wide(self.tree.top, self.place)) / 2.).clamp(0., BESIDE);
        self.one(self.tree.top, (beside, across.now - 2. * beside), across.least - 2. * beside, 0.)
    }

    /// One with all that comes from it, over `wide` from `left`: where all of it ends. `least` is how wide it has it at the narrowest.
    fn one(&mut self, at: usize, (left, wide): (f32, f32), least: f32, top: f32) -> f32 {
        let one = &self.places[at];
        let (form, widest) = if at == self.tree.top { (Form::Top, TOP_WIDEST) } else { (Form::Tree, WIDEST) };
        let own = wide.min(widest);
        let tall = (self.high)(one, form, least.min(widest));
        let rect = Rect { left: left + (wide - own) / 2., top, wide: own, high: tall };
        self.laid.rects.push((at, form, rect));
        // (It has the room it needs at the narrowest; a line goes on from where its words end now.)
        let drawn = if own > least.min(widest) { (self.high)(one, form, own).min(tall) } else { tall };
        let foot = (rect.middle().0, top + drawn);
        let mut end = top + tall;
        let (mut rows, mut feet): (Vec<Row>, Vec<(usize, usize, (f32, f32))>) = (Vec::new(), Vec::new());
        for row in &self.tree.rows[at] {
            let from = end + DOWN;
            // What is left over goes to each alike.
            let widths: Vec<f32> = row.iter().map(|one| self.tree.wide(*one, self.place)).collect();
            let taken = widths.iter().sum::<f32>() + APART * (row.len() as f32 - 1.);
            let more = |all: f32| (all - taken).max(0.) / row.len() as f32;
            let (more, more_at_least) = (more(wide), more(least));
            let mut x = left;
            let mut ones = Vec::new();
            for (one, width) in row.iter().zip(&widths) {
                let first = self.laid.rects.len();
                end = end.max(self.one(*one, (x, width + more), width + more_at_least, from));
                let its = &self.laid.rects[first..];
                let (its_left, its_right) = its.iter().fold((f32::MAX, f32::MIN), |(left, right), (.., rect)| (left.min(rect.left), right.max(rect.left + rect.wide)));
                let own = its[0].2;
                let to = (own.middle().0, from);
                let state = self.places[*one].state.to_string();
                // From each it waits for, but where another it waits for says so already; and past all that stands between.
                let before: Vec<Line> = feet.iter().filter_map(|(other, at_row, foot)| {
                    let is_after = self.places[*one].after.contains(&self.places[*other].key);
                    let is_said = || feet.iter().any(|(between, ..)| between != other && self.places[*one].after.contains(&self.places[*between].key) && Tree::waits(self.places, *between, *other, &mut Vec::new()));
                    if !is_after || is_said() {
                        return None;
                    }
                    let has_some = !self.tree.rows[*other].is_empty();
                    let mut past = Vec::new();
                    let mut x = foot.0;
                    for (n, row) in rows.iter().enumerate().skip(*at_row) {
                        let top = match n == *at_row {
                            true if !has_some => foot.1,
                            true => foot.1 + DOWN,
                            false => row.top,
                        };
                        x = if n == *at_row && !has_some { x } else { row.free(x, self.wide) };
                        past.push((x, top, row.end));
                    }
                    Some(Line { from: *foot, to, past, is_bent: true, state: state.clone() })
                }).collect();
                let is_first = before.is_empty();
                self.laid.lines.extend(before);
                if is_first {
                    // (One of a later row waits for somebody, but for two that wait for each other.)
                    let past = rows.iter().map(|row| (row.free(foot.0, self.wide), row.top, row.end)).collect();
                    self.laid.lines.push(Line { from: foot, to, past, is_bent: true, state });
                }
                ones.push((*one, its_left, its_right));
                x += width + more + APART;
            }
            for one in row {
                let (_, form, rect) = self.laid.rects.iter().rfind(|(at, ..)| at == one).copied().expect("it was laid just now");
                let words = (self.high)(&self.places[*one], form, rect.wide).min(rect.high);
                feet.push((*one, rows.len(), (rect.middle().0, rect.top + words)));
            }
            rows.push(Row { ones, top: from, end });
        }
        end
    }
}

/// Those that stand under the tree, as many in a row as there is room for, each row in the middle: where they end.
fn rows_under(places: &[Place], apart: &[usize], top: f32, across: Across, rects: &mut Vec<(usize, Form, Rect)>, window: &mut Window, cx: &mut App) -> f32 {
    if apart.is_empty() {
        return top;
    }
    let small = style(text::SMALL, cx).size.unwrap_or(body(cx));
    let sign = f32::from(signs::across(cx));
    let mut rows: Vec<(f32, Vec<(usize, f32)>)> = Vec::new();
    for at in apart {
        let one = &places[*at];
        let wide = width_of(one.name, small, window, cx) + one.foot.map_or(0., |foot| width_of(foot, small, window, cx) + 10.) + sign + 26.;
        let wide = wide.ceil().min(WIDEST);
        match rows.last_mut() {
            Some((taken, row)) if *taken + APART + wide <= across.least => {
                *taken += APART + wide;
                row.push((*at, wide));
            }
            _ => rows.push((wide, vec![(*at, wide)])),
        }
    }
    let mut y = top + DOWN * 0.7;
    for (taken, row) in rows {
        let mut x = (across.now - taken) / 2.;
        let mut tall: f32 = 0.;
        for (at, wide) in &row {
            tall = tall.max(high(&places[*at], Form::Line, *wide, window, cx));
        }
        for (at, wide) in row {
            rects.push((at, Form::Line, Rect { left: x, top: y, wide, high: tall }));
            x += wide + APART;
        }
        y += tall + BETWEEN;
    }
    y
}

/// A line for each, one under the other.
fn list(places: &[Place], tree: &Tree, across: Across, window: &mut Window, cx: &mut App) -> Laid {
    let mut read = Vec::new();
    tree.read(tree.top, 0, &mut read);
    let mut laid = Laid { rects: Vec::new(), lines: Vec::new(), high: 0. };
    let sign = f32::from(signs::across(cx));
    // Where the sign is of the last one at each depth.
    let mut last: Vec<(f32, f32)> = Vec::new();
    let mut top = 0.;
    for (at, deep) in read {
        let left = deep as f32 * IN;
        let tall = high(&places[at], Form::Line, (across.least - left).max(80.), window, cx);
        let (x, y) = (left + 6. + sign / 2., top + 8. + sign / 2.);
        while last.len() > deep {
            last.pop();
        }
        if let Some((from, down)) = last.last() {
            laid.lines.push(Line { from: (*from, down + sign / 2. + 2.), to: (x - sign / 2. - 3., y), past: Vec::new(), is_bent: false, state: places[at].state.to_string() });
        }
        last.push((x, y));
        laid.rects.push((at, Form::Line, Rect { left, top, wide: across.now - left, high: tall }));
        top += tall + BETWEEN;
    }
    laid.high = top + 4.;
    laid
}

pub fn map(id: &str, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let across = cx.try_global::<Across>().copied().unwrap_or_else(|| {
        // (Alone on a page, in a card there.)
        let across = (alone(window, cx) - 48.).min(if is_folded(cx) { 480. } else { 260. });
        Across { now: across, least: across }
    });
    let places: Vec<Place> = holds.iter().filter_map(place).collect();
    let laid = lay(&places, across, window, cx);
    // Who can be gone to by the arrows: all but one that opens nothing.
    let goes: Vec<(FocusHandle, Rect, Call)> = laid.rects.iter().filter_map(|(at, _, rect)| {
        let one = &places[*at];
        let focus = kept.get_or_make(&format!("{}, its keys", one.node.id), || cx.new(|cx| cx.focus_handle())).read(cx).clone();
        Some((focus, *rect, one.call?.clone()))
    }).collect();
    let goes = Rc::new(goes);
    let is_open = places.iter().any(|one| one.is_open);
    let mut drawn: Vec<AnyElement> = Vec::new();
    for (at, form, rect) in &laid.rects {
        drawn.push(boxed(&places[*at], *form, *rect, &goes, is_open, kept, cx));
    }
    let look = &cx.global::<CurrentLook>().0;
    let (quiet, now, you) = (hsla(look.color(token::COLOR_TEXT_SECONDARY)).opacity(0.45), hsla(look.color(token::COLOR_GLOW)), hsla(look.color(token::COLOR_WARNING)));
    let Laid { mut lines, high, .. } = laid;
    // (Those with a colour are drawn over the others.)
    lines.sort_by_key(|line| !line.state.is_empty());
    let under = canvas(|_, _, _| (), move |bounds, _, window, _| {
        for line in &lines {
            let colour = match line.state.as_str() {
                "working" => now,
                "needs-you" => you,
                _ => quiet,
            };
            paint(line, colour, bounds.origin, window);
        }
    });
    div().id(SharedString::from(id.to_string())).relative().w(px(across.now)).h(px(high)).flex_none().child(under.absolute().inset_0()).children(drawn).into_any_element()
}

/// A place where it stands. A press opens it, and so does Enter.
fn boxed(one: &Place, form: Form, rect: Rect, goes: &Rc<Vec<(FocusHandle, Rect, Call)>>, is_open: bool, kept: &mut Typed, cx: &mut App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let radius = px(look.size(token::RADIUS_MD));
    let (ring, hover) = (hsla(look.color(token::COLOR_ACCENT)), cx.theme().muted);
    let (fill, edge) = if one.is_open { (cx.theme().group_box, cx.theme().border) } else { (gpui::transparent_black(), gpui::transparent_black()) };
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
        .child(inside(one, form, cx))
        .children(probe(format!("{} (place)", one.node.id), cx))
        .aria_label(one.spoken.to_string());
    let Some(call) = one.call.cloned() else { return place.role(Role::Group).into_any_element() };
    let at = goes.iter().position(|(_, known, _)| *known == rect).unwrap_or_default();
    let focus = goes[at].0.clone();
    let (goes, press) = (goes.clone(), Rc::new(RefCell::new(kept.clone())));
    let (by_key, pressed) = (call.clone(), press.clone());
    place
        .role(Role::Button)
        .track_focus(&focus)
        .tab_index(0)
        .cursor_pointer()
        .hover(move |place| place.bg(hover.opacity(0.6)))
        .focus_visible(move |place| place.border_color(ring))
        .on_key_down(move |key: &KeyDownEvent, window, cx| {
            if key.keystroke.modifiers.modified() {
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
                crate::press(call.clone(), &press.borrow(), window, cx);
            }
        })
        .into_any_element()
}

fn paint(line: &Line, colour: Hsla, from: Point<Pixels>, window: &mut Window) {
    const ROUND: f32 = 7.;
    let at = |x: f32, y: f32| from + point(px(x), px(y));
    let ((x, y), (to_x, to_y)) = (line.from, line.to);
    let mut path = PathBuilder::stroke(px(if line.state.is_empty() { 1.2 } else { 1.6 }));
    path.move_to(at(x, y));
    if line.is_bent {
        // (Bent only between the rows, and straight past what stands in one.)
        let (mut x, mut y) = (x, y);
        for (past_x, past_y, end) in line.past.iter().copied().chain([(to_x, to_y, to_y)]) {
            let half = (past_y - y) / 2.;
            path.cubic_bezier_to(at(past_x, past_y), at(x, y + half), at(past_x, past_y - half));
            path.line_to(at(past_x, end));
            (x, y) = (past_x, end);
        }
    } else {
        let round = ROUND.min((to_x - x).abs()).min((to_y - y).abs());
        path.line_to(at(x, to_y - round));
        path.curve_to(at(x + round, to_y), at(x, to_y));
        path.line_to(at(to_x, to_y));
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Who is there, by key, each with whom it comes from and what it waits for.
    fn tree<'a>(node: &'a Node, of: &[(&'a str, &'a str, &'a str)]) -> (Vec<Place<'a>>, Tree) {
        let one = |(key, within, after): &(&'a str, &'a str, &'a str)| Place { node, spoken: "", name: key, about: None, foot: None, sign: "now", key, within: Some(*within).filter(|within| !within.is_empty()), after: after.split_whitespace().collect(), state: "", is_open: false, call: None };
        let places: Vec<Place> = of.iter().map(one).collect();
        let tree = Tree::of(&places);
        (places, tree)
    }

    fn node() -> Node {
        Node { id: "a".into(), region: dry_core::Region::Content, element: Element::Separator }
    }

    #[test]
    fn who_waits_for_another_stands_under_it_and_those_at_once_beside_each_other() {
        let node = node();
        let (_, one) = tree(&node, &[("m", "", ""), ("cart", "m", ""), ("page", "cart", ""), ("till", "cart", ""), ("test", "cart", "page till"), ("pay", "m", "cart")]);
        assert_eq!(one.rows[0], [vec![1], vec![5]]);
        assert_eq!(one.rows[1], [vec![2, 3], vec![4]]);
        assert_eq!((one.wide(0, 100.), one.wide(1, 100.)), (212., 212.));
        let mut read = Vec::new();
        one.read(0, 0, &mut read);
        assert_eq!(read, [(0, 0), (1, 1), (2, 2), (3, 2), (4, 2), (5, 1)]);
    }

    /// The points of a line, as it is painted.
    fn points(line: &Line) -> Vec<(f32, f32)> {
        let (mut at, mut points) = (line.from, Vec::new());
        for (x, y, end) in line.past.iter().copied().chain([(line.to.0, line.to.1, line.to.1)]) {
            let half = (y - at.1) / 2.;
            points.extend((0..=40).map(|n| {
                let (t, u) = (n as f32 / 40., 1. - n as f32 / 40.);
                let of = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
                (of(at.0, at.0, x, x), of(at.1, at.1 + half, y - half, y))
            }));
            points.extend((0..=40).map(|n| (x, y + (end - y) * n as f32 / 40.)));
            at = (x, end);
        }
        points
    }

    fn laid(of: &[(&str, &str, &str)], wide: f32) -> Laid {
        let node = node();
        let (places, tree) = tree(&node, of);
        // (Of heights of their own, as names on one line or two give them.)
        let mut high = |one: &Place, _: Form, _: f32| 60. + 17. * (one.key.len() % 3) as f32;
        let mut lays = Lays { places: &places, tree: &tree, place: 120., high: &mut high, wide, laid: Laid { rects: Vec::new(), lines: Vec::new(), high: 0. } };
        lays.all(Across { now: wide, least: wide });
        lays.laid
    }

    /// The case that was seen: the third waits for the first and for the second, which waits for the first.
    #[test]
    fn no_line_goes_through_the_words_of_another_and_none_says_twice_who_waits() {
        let chain = [("m", "", ""), ("a", "m", ""), ("bb", "m", "a"), ("ccc", "m", "a bb")];
        assert_eq!(laid(&chain, 900.).lines.len(), 3);
        let many: [&[(&str, &str, &str)]; 6] = [
            &[("m", "", ""), ("a", "m", ""), ("a1", "a", ""), ("a22", "a", "a1"), ("a3", "a", "a1"), ("a4", "a", "a1"), ("bb", "m", "a")],
            &chain,
            &[("m", "", ""), ("a", "m", ""), ("bb", "m", ""), ("ccc", "m", "bb"), ("d", "m", "a ccc"), ("ee", "m", "d a")],
            &[("m", "", ""), ("a", "m", ""), ("a1", "a", ""), ("a22", "a", ""), ("a3", "a", "a1 a22"), ("a4", "a", "a1 a3"), ("bb", "m", "a"), ("b1", "bb", ""), ("ccc", "m", "a"), ("d", "m", "a ccc bb")],
            &[("m", "", ""), ("a", "m", "bb"), ("bb", "m", "a"), ("ccc", "m", "a"), ("d", "m", "ccc")],
            &[("m", "", ""), ("a", "m", ""), ("a1", "a", ""), ("bb", "m", ""), ("b1", "bb", ""), ("b22", "bb", "b1"), ("ccc", "m", "a"), ("d", "m", "bb ccc")],
        ];
        for of in many {
            // (The first is as narrow as the tree may be: narrower, it is a list.)
            let node = node();
            let narrowest = tree(&node, of).1;
            for wide in [narrowest.wide(narrowest.top, 120.), 620., 900., 1500.] {
                let laid = laid(of, wide);
                for line in &laid.lines {
                    let through = |(x, y): (f32, f32)| laid.rects.iter().find(|(.., rect)| x > rect.left + 1. && x < rect.left + rect.wide - 1. && y > rect.top + 1. && y < rect.top + rect.high - 1. && line.from.1 < rect.top + rect.high - 20. && !(rect.top < line.from.1 && line.from.1 <= rect.top + rect.high)).map(|(at, ..)| of[*at].0);
                    let met: Vec<&str> = points(line).into_iter().filter_map(through).collect();
                    assert!(met.is_empty(), "{line:?} goes through {met:?} at {wide}");
                    assert!(points(line).iter().all(|(x, _)| (0. ..=wide).contains(x)), "{line:?} leaves the map at {wide}");
                }
            }
        }
    }

    #[test]
    fn two_that_wait_for_each_other_and_one_from_nobody_who_is_there_have_a_place() {
        let node = node();
        let (places, one) = tree(&node, &[("m", "", ""), ("a", "m", "b"), ("b", "m", "a"), ("c", "gone", "")]);
        assert_eq!(one.rows[0].iter().flatten().count(), 3);
        assert_eq!(one.apart(&places).len(), 3);
        assert!(one.without(&[1, 2, 3]).rows[0].is_empty());
    }

    #[test]
    fn one_step_back_leads_from_somebody_to_all_of_it_and_from_there_to_the_map() {
        let press = |of: &[(&str, &str)]| Call { tool: "open-quest".into(), with: of.iter().map(|(name, words)| ((*name).into(), Given::Words((*words).into()))).collect() };
        let somebody = press(&[("quest", "a-shop"), ("item", "cart"), ("page", "")]);
        assert_eq!(back(&somebody, "yes"), press(&[("quest", "a-shop")]));
        assert_eq!(back(&press(&[("quest", "a-shop"), ("item", ""), ("page", "")]), "yes"), press(&[]));
        assert_eq!(back(&press(&[("quest", "a-shop"), ("item", ""), ("page", "goal")]), "yes"), press(&[]));
        assert_eq!(back(&press(&[("quest", "a-shop"), ("item", "cart")]), "log"), press(&[("quest", "a-shop"), ("item", "cart"), ("page", "log")]));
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
