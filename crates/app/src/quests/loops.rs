//! loops.rs: the elements `loops` and `flow` (`ui/elements/`). What each loop says is laid out by the
//! components in `ui/components/`; here is only where the cards stand, which are folded, and the signs with
//! the lines between them.
//!
//! ```text
//!   none is open, few go on        one is open, or many go on
//!   ┌ card ─┐ ┌ card ─┐            ┌ the open one, whole ┐
//!   └───────┘ └───────┘            └─────────────────────┘
//!   ┌ card ─┐                      ● line    ● line    ○ line
//!   └───────┘                      ● line    [Show all 29]
//!
//!   side by side, with room for it       without
//!             ┌─[● one    ]─┐            ● shared
//!   shared ●──┼╌[◐ another]╌┼──○ whole   ├─[● one    ]
//!             └╌[◐ a third]╌┘            ├╌[◐ another]
//!                                        ○ whole
//! ```

use dry_core::id as token;
use dry_core::ui::{Call, CardLook, Element, Icon, Node, icon, measure, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, AppContext, Div, FocusHandle, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px, relative};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{Sizable, h_flex, v_flex};

use crate::bridge::{CurrentLook, hsla};
use crate::chat::ink::language;
use crate::components::Typed;
use crate::panes::sees_size;
use crate::elements::{body, gap, held, measured, measured_px, probe, stack};
use crate::text::{self, InStyle as _, style};

/// How many places with nothing in them close the canvas, so that its last line's cards are no wider than
/// the others (as a `grid`).
const EMPTY_PLACES: usize = 8;
/// The most letters all steps of a small flow have together, to stand beside their signs.
const SHORT: usize = 34;

/// What the canvas remembers from one drawing to the next.
struct Kept {
    shows_all: bool,
    focus: FocusHandle,
    /// The open one in the drawing before.
    open: Option<String>,
}

/// Its nodes, where this is a card that is `picked`, or one that is not.
fn card(node: &Node, picked: bool) -> Option<&[Node]> {
    match &node.element {
        Element::Card { look, holds, .. } if (*look == CardLook::Picked) == picked => Some(holds),
        _ => None,
    }
}

/// How the loop of a card stands, by its first line.
fn state(holds: &[Node]) -> &str {
    holds.iter().find_map(|node| if let Element::StatusLine { state, .. } = &node.element { Some(&**state) } else { None }).unwrap_or_default()
}

/// It goes on as it should, so it may be behind the button for the rest.
fn goes_well(holds: &[Node]) -> bool {
    matches!(state(holds), "working" | "waiting") && holds.iter().all(|node| matches!(node.element, Element::StatusLine { .. } | Element::Flow { .. }))
}

/// Some of its steps stand beside each other.
fn parts(holds: &[Node]) -> bool {
    holds.iter().any(|node| matches!(&node.element, Element::Flow { steps, .. } if steps.lines().any(|line| beside(step(line).0).1 != Beside::No)))
}

/// What closes the open one: the call of the button that names no depth.
fn closes(holds: &[Node]) -> Option<Call> {
    holds.iter().find_map(|node| match &node.element {
        Element::Button { call: Some(call), .. } if &*call.tool == "open_quest" && !call.with.iter().any(|(name, _)| &**name == "depth") => Some(call.clone()),
        Element::Row { holds } => closes(holds),
        _ => None,
    })
}

pub fn loops(id: &str, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let is = kept.get_or_make(id, || cx.new(|cx| Kept { shows_all: false, focus: cx.focus_handle(), open: None }));
    let open = holds.iter().find(|node| card(node, true).is_some());
    let close = open.and_then(|node| card(node, true)).and_then(closes);
    // Another one was opened: the line that was pressed is gone, so the keys go to the canvas.
    let opened = open.map(|node| node.id.to_string());
    if opened != is.read(cx).open {
        is.update(cx, |is, _| is.open = opened.clone());
        if opened.is_some() && !cx.has_global::<crate::view::Probe>() {
            let focus = is.read(cx).focus.clone();
            window.defer(cx, move |window, cx| window.focus(&focus, cx));
        }
    }
    let going: Vec<&Node> = holds.iter().filter(|node| card(node, true).is_none()).collect();
    let folds = |node: &Node| card(node, false).is_some_and(|holds| state(holds) != "ended");
    let count = |measure| f32::from(measured_px(measure, cx)) as usize;
    let is_folded = open.is_some() || going.iter().filter(|node| folds(node)).count() > count(measure::LOOPS_WHOLE);
    let shown = count(measure::LOOPS_SHOWN);
    let (between, shows_all) = (gap(cx), is.read(cx).shows_all);
    let least = measured_px(if is_folded { measure::LOOPS_LINE } else { measure::LOOPS_TILE }, cx);
    let place = || div().flex_grow(1.).flex_shrink(1.).flex_basis(least).min_w_0();

    let mut drawn: Vec<Div> = Vec::new();
    if let Some(node) = open {
        drawn.push(measured(div().w_full().flex().pb(between), std::slice::from_ref(node), cx).child(held(node, kept, window, cx)));
    }
    let mut hidden = 0;
    for (at, node) in going.iter().enumerate() {
        let line = card(node, false).filter(|_| is_folded && folds(node));
        if !shows_all && at >= shown && line.is_some_and(goes_well) {
            hidden += 1;
            continue;
        }
        // (One that parts into several has a line of its own, with room for them.)
        let place = if !is_folded && card(node, false).is_some_and(parts) { place().flex_basis(relative(1.)) } else { place() };
        let place = place.flex().items_stretch().pb(between);
        drawn.push(match line {
            // Of a folded one its first line stands there, and what was off with it.
            Some(line) => {
                let said: Vec<Node> = line.iter().enumerate().filter(|(at, node)| *at == 0 || matches!(node.element, Element::Card { .. })).map(|(_, node)| node.clone()).collect();
                place.child(stack(&said, kept, window, cx))
            }
            None => measured(place, std::slice::from_ref(*node), cx).child(held(node, kept, window, cx)),
        });
    }
    let empty = (0..EMPTY_PLACES).map(|_| place().h(px(0.)));
    let rest = (is_folded && (hidden > 0 || shows_all && going.len() > shown)).then(|| {
        let say = language(cx);
        let label = if shows_all { say.say(word::QUESTS_SHOW_FEWER).to_string() } else { say.fill(word::QUESTS_SHOW_ALL, &[("count", &going.len().to_string())]) };
        let is = is.clone();
        Button::new(SharedString::from(format!("{id}, the rest"))).label(label).ghost().small().on_click(move |_, window, cx| {
            is.update(cx, |is, _| is.shows_all = !is.shows_all);
            window.refresh();
        })
    });
    let focus = is.read(cx).focus.clone();
    let kept = kept.clone();
    v_flex()
        .id(SharedString::from(id.to_string()))
        .track_focus(&focus)
        .w_full()
        .on_key_down(move |key: &KeyDownEvent, window, cx| {
            match key.keystroke.key.as_str() {
                "right" | "down" => window.focus_next(cx),
                "left" | "up" => window.focus_prev(cx),
                "escape" => match &close {
                    Some(close) => crate::press(close.clone(), &kept, window, cx),
                    None => return,
                },
                _ => return,
            }
            cx.stop_propagation();
        })
        .child(div().w_full().flex().flex_row().flex_wrap().items_stretch().gap_x(between).children(drawn).children(empty))
        .children(rest.map(|rest| h_flex().w_full().child(rest)))
        .into_any_element()
}

// ── The flow ─────────────────────────────────────────────────────────────

/// `now: is tried` as its sign and its name.
fn step(line: &str) -> (&str, &str) {
    line.split_once(':').map_or((line.trim(), ""), |(sign, name)| (sign.trim(), name.trim()))
}

/// How a step stands to those beside it: not beside any, or in a frame, which is a broken line where it is made in a
/// copy of its own.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    No,
    Folder,
    Copy,
}

/// `now copy` as its sign and how it stands.
fn beside(sign: &str) -> (&str, Beside) {
    match sign.split_once(' ') {
        Some((sign, "copy")) => (sign, Beside::Copy),
        Some((sign, "beside")) => (sign, Beside::Folder),
        _ => (sign, Beside::No),
    }
}

/// What a sign says to whoever cannot see it.
fn told(sign: &str, cx: &App) -> &'static str {
    let known = match sign {
        "good" => word::QUESTS_SIGN_GOOD,
        "now" => word::QUESTS_SIGN_NOW,
        "waits" => word::QUESTS_SIGN_WAITS,
        "again" => word::QUESTS_SIGN_AGAIN,
        "untried" => word::QUESTS_SIGN_UNTRIED,
        "stuck" => word::QUESTS_SIGN_STUCK,
        "left" => word::QUESTS_SIGN_LEFT,
        "said" => word::QUESTS_SIGN_SAID,
        _ => word::QUESTS_SIGN_NEXT,
    };
    language(cx).say(known)
}

/// How wide a sign is.
fn across(cx: &App) -> Pixels {
    (body(cx) * 1.1).round()
}

/// Each sign has a form of its own, so that none is told by its colour alone.
fn sign(name: &str, cx: &App) -> Div {
    let look = &cx.global::<CurrentLook>().0;
    let colour = |of| hsla(look.color(of));
    let size = across(cx);
    let quiet = colour(token::COLOR_TEXT_SECONDARY);
    let ring = |colour| div().flex_none().size(size).rounded_full().border(px(1.5)).border_color(colour).flex().items_center().justify_center();
    let drawn = |icon: Icon, colour, size| text::sign(icon).size(size).text_color(colour);
    let alone = |icon: Icon, of| div().flex_none().size(size).flex().items_center().justify_center().child(drawn(icon, colour(of), size * 0.9));
    match name {
        "good" => ring(colour(token::COLOR_SUCCESS)).child(drawn(icon::DONE, colour(token::COLOR_SUCCESS), size * 0.65)),
        "now" => ring(colour(token::COLOR_ACCENT)).child(div().size(size * 0.5).rounded_full().bg(colour(token::COLOR_ACCENT))),
        // Half of its centre: it is its turn, and nothing goes on.
        "waits" => ring(quiet).child(div().w(size * 0.25).h(size * 0.5).rounded_l_full().bg(quiet)).child(div().w(size * 0.25)),
        "again" => alone(icon::AGAIN, token::COLOR_TEXT_PRIMARY),
        "said" => alone(icon::SAID, token::COLOR_TEXT_SECONDARY),
        "untried" => ring(quiet).child(drawn(icon::NOT_TRIED, quiet, size * 0.65)),
        "left" => ring(quiet.opacity(0.6)).child(drawn(icon::LEFT_OUT, quiet, size * 0.65)),
        "stuck" => ring(colour(token::COLOR_ERROR)).child(drawn(icon::STUCK, colour(token::COLOR_ERROR), size * 0.65)),
        _ => ring(quiet.opacity(0.6)),
    }
}

/// Spoken as one thing: each step with what its sign means.
fn spoken(id: &SharedString, steps: &[(&str, &str)], cx: &App) -> Stateful<Div> {
    let say = |(sign, name): &(&str, &str)| {
        let (sign, stands) = beside(sign);
        let own = (stands == Beside::Copy).then(|| language(cx).say(word::QUESTS_OWN_COPY).to_string());
        let named = [Some(name.replace('\t', ", ")).filter(|name| !name.is_empty()), own].into_iter().flatten().collect::<Vec<_>>().join(", ");
        if named.is_empty() { told(sign, cx).to_string() } else { format!("{named}: {}", told(sign, cx)) }
    };
    div().id(id.clone()).role(Role::Image).aria_label(steps.iter().map(say).collect::<Vec<_>>().join(", "))
}

/// One step: its sign, and beside it what the element holds. `goes_on`: the line goes down to the next one.
pub fn step_with(id: &str, steps: &str, goes_on: bool, holds: &[Node], kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let first = steps.lines().next().map_or(("next", ""), step);
    let line = lines(cx);
    let between = gap(cx);
    let (called, stands) = beside(first.0);
    if stands != Beside::No {
        // On a branch of the line, its sign in the frame that its card would have.
        let holds = if let [Node { element: Element::Card { holds, .. }, .. }] = holds { holds } else { holds };
        let its = spoken(&format!("{id}, its sign").into(), &[first], cx).flex_none().pt(px(3.)).child(sign(called, cx));
        let words = div().flex_1().min_w_0().child(stack(holds, kept, window, cx));
        let inset = px(cx.global::<CurrentLook>().0.size(token::SPACE_INSET_MD));
        let framed = framed(stands, cx).flex_1().p(inset).items_start().gap(between).child(its).child(words);
        let branch = branch(inset + px(3.) + across(cx) / 2., goes_on.then_some(between), cx);
        return div().w_full().min_w_0().flex().items_stretch().child(branch).child(framed).into_any_element();
    }
    // Down to the next one's sign, over the gap between the two.
    let down = goes_on.then(|| div().absolute().left(across(cx) / 2. - px(0.5)).top(across(cx) + px(6.)).bottom(-between).w(px(1.)).bg(line));
    let at_left = spoken(&format!("{id}, its sign").into(), &[first], cx).relative().flex_none().w(across(cx)).pt(px(3.)).child(sign(called, cx)).children(down);
    div().w_full().min_w_0().flex().items_stretch().gap(between).child(at_left).child(div().flex_1().min_w_0().child(stack(holds, kept, window, cx))).into_any_element()
}

/// All steps on one line, and the rounds under them.
pub fn steps(id: &str, steps: &str, window: &mut Window, cx: &mut App) -> AnyElement {
    let (rounds, steps): (Vec<&str>, Vec<&str>) = steps.lines().filter(|line| !line.trim().is_empty()).partition(|line| BARS.contains(&step(line).0));
    let bars = (!rounds.is_empty()).then(|| bars(id, &rounds, cx));
    let steps: Vec<(&str, &str)> = steps.into_iter().map(step).collect();
    let parts = steps.iter().any(|(sign, _)| beside(sign).1 != Beside::No);
    let signs = (!steps.is_empty()).then(|| if parts { fork(id, &steps, window, cx) } else { signs(id, steps, cx) });
    v_flex().w_full().min_w_0().gap(gap(cx)).children(signs).children(bars).into_any_element()
}

fn lines(cx: &App) -> Hsla {
    hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY)).opacity(0.6)
}

/// The frame of one that stands beside others.
fn framed(stands: Beside, cx: &App) -> Div {
    let look = &cx.global::<CurrentLook>().0;
    let edge = hsla(look.color(token::COLOR_TEXT_SECONDARY));
    let frame = h_flex().min_w_0().rounded(px(look.size(token::RADIUS_MD))).border_1();
    if stands == Beside::Copy { frame.border_dashed().border_color(edge) } else { frame.border_color(edge.opacity(0.35)) }
}

/// The line down at the left of a frame, and the one from it to the frame, `at` this height. `on`: over this gap to
/// what comes next.
fn branch(at: Pixels, on: Option<Pixels>, cx: &App) -> Div {
    let (line, left) = (lines(cx), across(cx) / 2. - px(0.5));
    let down = div().absolute().left(left).top_0().w(px(1.)).bg(line);
    let down = match on {
        Some(gap) => down.bottom(-gap),
        None => down.h(at),
    };
    div().relative().flex_none().w(across(cx) + gap(cx)).child(down).child(div().absolute().left(left).right_0().top(at).h(px(1.)).bg(line))
}

/// Steps of which some stand beside each other: from the left to the right where there is room, else down.
fn fork(id: &str, steps: &[(&str, &str)], window: &mut Window, cx: &mut App) -> AnyElement {
    let across_all = window.use_keyed_state(SharedString::from(format!("{id}, how wide")), cx, |_, _| Pixels::ZERO);
    let is_wide = *across_all.read(cx) >= measured_px(measure::FLOW_FORK, cx);
    let sees = sees_size(move |size, cx| across_all.update(cx, |seen, _| std::mem::replace(seen, size.width) != size.width));
    let line = lines(cx);
    let quiet = hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY));
    let (between, small, high) = (gap(cx), px(6.), (body(cx) * 2.).round());
    let note = style(text::NOTE, cx);
    let of = |(sign, _): &(&str, &str)| beside(sign).1;
    let words = |name: &str, is_quiet: bool| div().min_w_0().in_style(&style(text::SMALL, cx)).when(is_quiet, |words| words.text_color(quiet)).child(name.to_string());
    let alone = |&(sign, name): &(&str, &str)| h_flex().min_w_0().gap(small).child(self::sign(sign, cx)).child(words(name, !matches!(sign, "now" | "waits" | "again" | "stuck")));
    // A row of its own: its sign, what it is, whether it is a copy, and at the end who has it.
    let part = |&(sign, name): &(&str, &str)| {
        let (sign, stands) = beside(sign);
        let (name, who) = name.split_once('\t').unwrap_or((name, ""));
        let own = (stands == Beside::Copy).then(|| div().flex_none().in_style(&note).text_color(quiet).child(language(cx).say(word::QUESTS_OWN_COPY)));
        let named = h_flex().min_w_0().gap(small).child(self::sign(sign, cx)).child(div().min_w_0().in_style(&style(text::SMALL, cx)).child(name.to_string())).children(own);
        let who = (!who.is_empty()).then(|| div().ml_auto().min_w_0().in_style(&note).text_color(quiet).child(who.to_string()));
        framed(stands, cx).flex_1().flex_wrap().min_h(high).px(between).py(px(3.)).gap_x(between).child(named).children(who)
    };
    let groups: Vec<&[(&str, &str)]> = steps.chunk_by(|one, other| (of(one) == Beside::No) == (of(other) == Beside::No)).collect();
    let drawn: Vec<Div> = groups.iter().enumerate().map(|(at, group)| {
        let (is_first, is_last, are_parts) = (at == 0, at + 1 == groups.len(), of(&group[0]) != Beside::No);
        if !is_wide {
            let rows = group.iter().enumerate().map(|(row, step)| {
                let goes_on = !(is_last && row + 1 == group.len());
                if are_parts {
                    return div().w_full().min_w_0().flex().items_stretch().child(branch(high / 2., goes_on.then_some(small), cx)).child(part(step));
                }
                let down = goes_on.then(|| div().absolute().left(across(cx) / 2. - px(0.5)).top(across(cx) + px(3.)).bottom(-small).w(px(1.)).bg(line));
                div().relative().w_full().min_w_0().children(down).child(alone(step))
            });
            return v_flex().w_full().min_w_0().gap(small).children(rows);
        }
        if !are_parts {
            // (Side by side with the parts, each step has the line's end at the side they are on.)
            let to = || div().flex_none().w(px(16.)).h(px(1.)).bg(line);
            return h_flex().flex_initial().min_w_0().max_w(px(180.)).gap(small).children((!is_first).then(to)).child(v_flex().min_w_0().gap(small).children(group.iter().map(alone))).children((!is_last).then(to));
        }
        // The line up and down beside the rows, from the middle of the first to that of the last.
        let side = |is_left: bool, row: usize| {
            let (up, down) = (row > 0, row + 1 < group.len());
            let along = || div().absolute().w(px(1.)).bg(line).when(is_left, |line| line.left_0()).when(!is_left, |line| line.right_0());
            let above = up.then(|| [along().top(-small).h(small), along().top_0().h(relative(0.5))]).into_iter().flatten();
            let below = down.then(|| along().top(relative(0.5)).bottom_0());
            div().relative().flex_none().w(px(16.)).child(div().absolute().left_0().right_0().top(relative(0.5)).h(px(1.)).bg(line)).children(above).children(below)
        };
        let rows = group.iter().enumerate().map(|(row, step)| {
            div().w_full().min_w_0().flex().items_stretch().children((!is_first).then(|| side(true, row))).child(part(step)).children((!is_last).then(|| side(false, row)))
        });
        v_flex().flex_1().min_w_0().gap(small).children(rows)
    }).collect();
    let all = if is_wide { h_flex().w_full() } else { v_flex().w_full().gap(small) };
    let part = SharedString::from(format!("{id}, its steps"));
    spoken(&part, steps, cx).relative().w_full().min_w_0().child(all.min_w_0().children(drawn)).child(sees).children(probe(part.to_string(), cx)).into_any_element()
}

/// What a line of a round begins with.
const BARS: [&str; 7] = ["kept", "aside", "none", "best", "seen", "going", "wanted"];

/// The rounds beside each other, each as high as its number is beside the greatest, from zero.
fn bars(id: &str, lines: &[&str], cx: &App) -> Stateful<Div> {
    let look = &cx.global::<CurrentLook>().0;
    let (strong, quiet, good) = (hsla(look.color(token::COLOR_TEXT_PRIMARY)), hsla(look.color(token::COLOR_TEXT_SECONDARY)), hsla(look.color(token::COLOR_SUCCESS)));
    let (say, note) = (language(cx), style(text::NOTE, cx));
    let each: Vec<(&str, &str, &str)> = lines.iter().map(|line| { let (sign, rest) = step(line); let (number, called) = step(rest); (sign, number, called) }).collect();
    let as_number = |words: &str| words.parse::<f32>().unwrap_or_default().max(0.);
    let greatest = each.iter().map(|(_, number, _)| as_number(number)).fold(f32::MIN_POSITIVE, f32::max);
    let (high, line) = (body(cx) * 4., (body(cx) * 1.3).round());
    let height = |number: &str| high * (as_number(number) / greatest);
    let spoken = |(sign, number, called): &(&str, &str, &str)| {
        let round = if called.chars().all(|letter| letter.is_ascii_digit()) { say.fill(word::QUESTS_IN_ROUND, &[("round", called)]) } else { called.to_string() };
        match *sign {
            "wanted" => say.fill(word::QUESTS_BAR_WANTED, &[("number", number)]),
            "none" => say.fill(word::QUESTS_BAR_NONE, &[("round", &round)]),
            "going" => say.fill(word::QUESTS_BAR_GOING, &[("round", &round)]),
            sign => {
                let known = match sign { "best" => word::QUESTS_BAR_BEST, "seen" => word::QUESTS_BAR_SEEN, "aside" => word::QUESTS_BAR_ASIDE, _ => word::QUESTS_BAR_KEPT };
                say.fill(known, &[("round", &round), ("number", number)])
            }
        }
    };
    let bar = |(sign, number, called): &(&str, &str, &str)| {
        let is_best = matches!(*sign, "best" | "seen");
        let shape = div().w_full().h(height(number)).rounded_t(px(2.));
        let shape = match *sign {
            "best" | "seen" => shape.bg(strong),
            "kept" => shape.bg(quiet.opacity(0.45)),
            "aside" => shape.border_1().border_color(quiet),
            // Nothing is known of it, so it has no height: only its place.
            _ => div().w_full().h(px(0.)).border_b_1().border_dashed().border_color(quiet),
        };
        let tick = (*sign == "seen").then(|| text::sign(icon::DONE).size(body(cx) * 0.8).text_color(good));
        let number = h_flex().h(line).gap(px(2.)).justify_center().in_style(&if is_best { note.clone().bold() } else { note.clone() }).text_color(if is_best { strong } else { quiet }).child(number.to_string()).children(tick);
        let called = div().h(line).in_style(&note).text_center().whitespace_nowrap().text_color(if is_best { strong } else { quiet }).child(called.to_string());
        v_flex().flex_1().min_w_0().max_w(px(64.)).justify_end().child(number).child(shape).child(called)
    };
    // Across at the height of its number, over the line with what each is called.
    let wanted = each.iter().find(|(sign, ..)| *sign == "wanted").map(|(_, number, _)| div().absolute().left_0().right_0().bottom(line + height(number)).h(px(0.)).border_b_1().border_dashed().border_color(strong.opacity(0.7)));
    let part = SharedString::from(format!("{id}, its rounds"));
    let shown = each.iter().filter(|(sign, ..)| *sign != "wanted");
    let row = h_flex().relative().items_end().gap(px(6.)).h(high + line * 2.).children(shown.map(bar)).children(wanted).children(probe(part.to_string(), cx));
    div().id(part).role(Role::Image).aria_label(each.iter().map(spoken).collect::<Vec<_>>().join("; ")).w_full().min_w_0().child(row)
}

/// Each step with its sign.
fn signs(id: &str, steps: Vec<(&str, &str)>, cx: &App) -> AnyElement {
    let quiet = hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY));
    let is_short = steps.iter().map(|(_, name)| name.chars().count()).sum::<usize>() <= SHORT;
    let goes = steps.iter().position(|(sign, _)| matches!(*sign, "now" | "waits" | "again" | "stuck")).or_else(|| steps.iter().position(|(sign, _)| *sign == "next"));
    let longest = px(if is_short { 48. } else { 28. });
    let named = |(at, (sign, name)): (usize, &(&str, &str))| {
        let is_now = goes == Some(at) && *sign != "next";
        let words = div().flex_none().in_style(&style(text::SMALL, cx)).when(!is_now, |words| words.text_color(quiet)).child(name.to_string());
        let joined = (at > 0).then(|| div().flex_1().min_w(px(4.)).max_w(longest).h(px(1.)).bg(quiet.opacity(0.6)));
        [joined.map(IntoElement::into_any_element), Some(self::sign(sign, cx).into_any_element()), is_short.then(|| words.into_any_element())]
    };
    let signs: Vec<AnyElement> = steps.iter().enumerate().flat_map(named).flatten().collect();
    let around = px(6.);
    let row = h_flex().relative().w_full().min_w_0().gap(around).when(!is_short, |row| row.flex_wrap()).children(signs).children(probe(format!("{id}, its signs"), cx));
    let under = goes.filter(|_| !is_short).map(|at| div().w_full().min_w_0().truncate().in_style(&style(text::SMALL, cx)).text_color(quiet).child(steps[at].1.to_string()));
    let part = SharedString::from(format!("{id}, its steps"));
    spoken(&part, &steps, cx).w_full().min_w_0().child(v_flex().w_full().min_w_0().gap(around).child(row).children(under)).into_any_element()
}
