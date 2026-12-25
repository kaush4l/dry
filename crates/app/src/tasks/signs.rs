//! signs.rs: the elements `flow`, `pick` and `amount` (`ui/elements/`): the signs of who works on a loop, with the
//! lines between them, one thing of several to look at, and how much there is of something. Where a loop stands is
//! `map.rs`'s.
//!
//! ```text
//!   down                       across
//!   ◐ builder ◄──┐             ◐──○──○
//!   ⊗ tester  ───┘             ┆✓ ◐ ○┆──○     none of those in the frame waits for another
//!   ○ super agent
//! ```

use dry_core::id as token;
use dry_core::ui::{AmountLook, Call, FlowLook, Icon, PickLook, icon, measure, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, ClickEvent, Div, Hsla, InteractiveElement, IntoElement, ParentElement, PathBuilder, Pixels, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, point, px, relative};
use gpui_component::{ActiveTheme, h_flex, v_flex};

use crate::bridge::{CurrentLook, hsla};
use crate::chat::ink::language;
use crate::components::Typed;
use crate::elements::{body, gap, measured_px, probe, width_of};
use crate::text::{self, InStyle as _, style};

/// `now: builder` as its sign and its name.
pub fn step(line: &str) -> (&str, &str) {
    line.split_once(':').map_or((line.trim(), ""), |(sign, name)| (sign.trim(), name.trim()))
}

/// `wrong back` as its sign, and what is said of where it stands.
fn alone(sign: &str) -> (&str, &str) {
    sign.split_once(' ').unwrap_or((sign, ""))
}

/// What a sign says to whoever cannot see it.
fn told(sign: &str, cx: &App) -> &'static str {
    language(cx).say(meaning(sign))
}

/// What a sign means, in words.
pub fn meaning(sign: &str) -> dry_core::ui::Word {
    match sign {
        "good" => word::QUESTS_SIGN_GOOD,
        "made" => word::QUESTS_SIGN_MADE,
        "now" => word::QUESTS_SIGN_NOW,
        "waits" => word::QUESTS_SIGN_WAITS,
        "you" => word::QUESTS_SIGN_YOU,
        "wrong" => word::QUESTS_SIGN_WRONG,
        "again" => word::QUESTS_SIGN_AGAIN,
        "untried" => word::QUESTS_SIGN_UNTRIED,
        "stuck" => word::QUESTS_SIGN_STUCK,
        "off" => word::QUESTS_SIGN_OFF,
        "left" => word::QUESTS_SIGN_LEFT,
        "said" => word::QUESTS_SIGN_SAID,
        "did" => word::QUESTS_SIGN_DID,
        "failed" => word::QUESTS_SIGN_FAILED,
        _ => word::QUESTS_SIGN_NEXT,
    }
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
    let (quiet, ink) = (colour(token::COLOR_TEXT_SECONDARY), colour(token::COLOR_TEXT_PRIMARY));
    let ring = |colour| div().flex_none().size(size).rounded_full().border(px(1.5)).border_color(colour).flex().items_center().justify_center();
    let drawn = |icon: Icon, colour, size| text::sign(icon).size(size).text_color(colour);
    let alone = |icon: Icon, colour| div().flex_none().size(size).flex().items_center().justify_center().child(drawn(icon, colour, size * 0.9));
    match name {
        "good" => ring(colour(token::COLOR_SUCCESS)).child(drawn(icon::DONE, colour(token::COLOR_SUCCESS), size * 0.65)),
        "made" => ring(quiet).child(drawn(icon::DONE, quiet, size * 0.65)),
        "now" => ring(colour(token::COLOR_GLOW)).child(div().size(size * 0.5).rounded_full().bg(colour(token::COLOR_GLOW))),
        // Half of its centre: it is its turn, and nothing goes on.
        "waits" => ring(quiet).child(div().w(size * 0.25).h(size * 0.5).rounded_l_full().bg(quiet)).child(div().w(size * 0.25)),
        "you" => {
            let colour = colour(token::COLOR_WARNING);
            let stroke = |high: f32| div().w(px(2.)).h(size * high).rounded_full().bg(colour);
            ring(colour).child(v_flex().items_center().gap(px(1.5)).child(stroke(0.3)).child(stroke(0.12)))
        }
        "wrong" => ring(ink).child(drawn(icon::STUCK, ink, size * 0.65)),
        "again" => alone(icon::AGAIN, ink),
        "said" => alone(icon::SAID, quiet),
        "did" => alone(icon::DONE, colour(token::COLOR_SUCCESS)),
        "failed" => alone(icon::STUCK, ink),
        "untried" => ring(quiet).child(drawn(icon::NOT_TRIED, quiet, size * 0.65)),
        "left" => ring(quiet.opacity(0.6)).child(drawn(icon::LEFT_OUT, quiet, size * 0.65)),
        "off" => ring(quiet).child(div().size(size * 0.32).bg(quiet)),
        "stuck" => ring(colour(token::COLOR_ERROR)).child(drawn(icon::STUCK, colour(token::COLOR_ERROR), size * 0.65)),
        _ => ring(quiet.opacity(0.6)),
    }
}

/// Spoken as one thing: each step with what its sign means.
fn spoken(id: &str, steps: &[(&str, &str)], cx: &App) -> Stateful<Div> {
    let say = |(sign, name): &(&str, &str)| {
        let (sign, _) = alone(sign);
        if name.is_empty() { told(sign, cx).to_string() } else { format!("{name}: {}", told(sign, cx)) }
    };
    div().id(SharedString::from(format!("{id}, its steps"))).role(Role::Image).aria_label(steps.iter().map(say).collect::<Vec<_>>().join(", "))
}

fn lines(cx: &App) -> Hsla {
    hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY)).opacity(0.6)
}

/// All steps, and the rounds beside them, or under them where there is no room.
pub fn steps(id: &str, steps: &str, look: FlowLook, window: &Window, cx: &App) -> AnyElement {
    let (rounds, steps): (Vec<&str>, Vec<&str>) = steps.lines().filter(|line| !line.trim().is_empty()).partition(|line| BARS.contains(&step(line).0));
    let least = measured_px(measure::FLOW_BAR, cx) * rounds.len() as f32 + px(BETWEEN * (rounds.len() as f32 - 1.));
    let bars = (!rounds.is_empty()).then(|| div().flex_grow(1.).flex_basis(least).min_w_0().child(bars(id, &rounds, cx)));
    let steps: Vec<(&str, &str)> = steps.into_iter().map(step).collect();
    let drawn = match (steps.is_empty(), look) {
        (true, _) => None,
        (_, FlowLook::Down) => Some(down(id, &steps, window, cx)),
        (_, FlowLook::Wide) => Some(wide(id, &steps, cx)),
        (_, FlowLook::Loose) => Some(loose(id, &steps, cx)),
        _ => Some(along(id, &steps, cx)),
    };
    if bars.is_none() {
        return div().w_full().min_w_0().children(drawn).into_any_element();
    }
    h_flex().w_full().min_w_0().flex_wrap().items_start().gap(gap(cx) * 2.).children(drawn.map(|drawn| div().flex_none().child(drawn))).children(bars).into_any_element()
}

/// A line for each, with its name; and from who sent the work back an arrow to the first.
fn down(id: &str, steps: &[(&str, &str)], window: &Window, cx: &App) -> AnyElement {
    let look = &cx.global::<CurrentLook>().0;
    let (quiet, ink, warn) = (hsla(look.color(token::COLOR_TEXT_SECONDARY)), hsla(look.color(token::COLOR_TEXT_PRIMARY)), hsla(look.color(token::COLOR_WARNING)));
    let small = style(text::SMALL, cx);
    let (high, wide, between) = ((body(cx) * 1.7).round(), across(cx), px(8.));
    let line = lines(cx);
    let row = |(at, (sign, name)): (usize, &(&str, &str))| {
        let (sign, _) = alone(sign);
        let colour = match sign {
            "you" => warn,
            "next" => quiet,
            _ => ink,
        };
        let next = (at + 1 < steps.len()).then(|| div().absolute().left(wide / 2. - px(0.5)).top((high + wide) / 2. + px(1.)).h(high - wide - px(2.)).w(px(1.)).bg(line));
        h_flex().relative().h(high).gap(between).child(self::sign(sign, cx)).child(div().whitespace_nowrap().text_color(colour).child(name.to_string())).children(next)
    };
    // Around the names between the two, from the end of the one's to that of the other's.
    let size = small.size.unwrap_or(body(cx));
    let ends = |at: usize| f32::from(wide + between) + width_of(steps[at].1, size, window, cx) + 6.;
    let from = steps.iter().position(|(sign, _)| alone(sign).1 == "back").filter(|at| *at > 0);
    let (row_high, row_half) = (f32::from(high), f32::from(high) / 2.);
    let out = from.map(|from| (0..=from).map(ends).fold(0., f32::max) + 14.);
    let arrow = from.zip(out).map(|(from, out)| {
        let (low, top) = ((ends(from), row_high * from as f32 + row_half), (ends(0), row_half));
        let paint = move |bounds: gpui::Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
            const ROUND: f32 = 7.;
            let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
            let mut way = PathBuilder::stroke(px(1.4));
            way.move_to(at(low.0, low.1));
            way.line_to(at(out - ROUND, low.1));
            way.curve_to(at(out, low.1 - ROUND), at(out, low.1));
            way.line_to(at(out, top.1 + ROUND));
            way.curve_to(at(out - ROUND, top.1), at(out, top.1));
            way.line_to(at(top.0, top.1));
            let mut head = PathBuilder::stroke(px(1.4));
            head.move_to(at(top.0 + 4.5, top.1 - 4.));
            head.line_to(at(top.0, top.1));
            head.line_to(at(top.0 + 4.5, top.1 + 4.));
            for path in [way.build(), head.build()].into_iter().flatten() {
                window.paint_path(path, ink);
            }
        };
        div().absolute().left_0().top_0().w(px(out + 2.)).h_full().child(canvas(|_, _, _| (), paint).size_full())
    });
    let rows = v_flex().relative().when_some(out, |rows, out| rows.min_w(px(out + 2.))).in_style(&small).children(steps.iter().enumerate().map(row)).children(arrow).children(probe(format!("{id}, its signs"), cx));
    spoken(id, steps, cx).min_w_0().overflow_hidden().child(rows).into_any_element()
}

/// Every step on one line; in a frame those of which none waits for another.
fn along(id: &str, steps: &[(&str, &str)], cx: &App) -> AnyElement {
    let quiet = hsla(cx.global::<CurrentLook>().0.color(token::COLOR_TEXT_SECONDARY));
    let is_beside = |one: &(&str, &str)| alone(one.0).1 == "beside";
    let one = |(sign, name): &(&str, &str)| {
        let name = (!name.is_empty()).then(|| div().in_style(&style(text::SMALL, cx)).text_color(quiet).child(name.to_string()));
        h_flex().flex_none().gap(px(5.)).child(self::sign(alone(sign).0, cx)).children(name)
    };
    let mut drawn: Vec<Div> = Vec::new();
    for group in steps.chunk_by(|one, other| is_beside(one) && is_beside(other)) {
        if !drawn.is_empty() {
            drawn.push(div().flex_none().w(px(9.)).h(px(1.)).bg(quiet.opacity(0.6)));
        }
        if is_beside(&group[0]) {
            drawn.push(h_flex().flex_none().gap(px(3.)).px(px(4.)).py(px(1.)).rounded(px(6.)).border_1().border_dashed().border_color(quiet).children(group.iter().map(one)));
        } else {
            drawn.push(one(&group[0]));
        }
    }
    let row = h_flex().relative().min_w_0().min_h(across(cx) + px(4.)).flex_wrap().gap(px(3.)).children(drawn).children(probe(format!("{id}, its signs"), cx));
    spoken(id, steps, cx).w_full().min_w_0().child(row).into_any_element()
}

/// Each in a column of its own, with its name under it.
fn wide(id: &str, steps: &[(&str, &str)], cx: &App) -> AnyElement {
    let line = |is_there: bool| div().flex_1().h(px(1.)).when(is_there, |line| line.bg(lines(cx)));
    let one = |(at, (sign, name)): (usize, &(&str, &str))| {
        let mark = h_flex().w_full().gap(px(4.)).child(line(at > 0)).child(self::sign(alone(sign).0, cx)).child(line(at + 1 < steps.len()));
        v_flex().flex_1().min_w_0().gap(px(6.)).child(mark).child(div().w_full().px(px(4.)).text_center().child(name.to_string()))
    };
    let row = h_flex().relative().w_full().max_w(px(660.)).mx_auto().items_start().children(steps.iter().enumerate().map(one)).children(probe(format!("{id}, its signs"), cx));
    spoken(id, steps, cx).w_full().min_w_0().child(row).into_any_element()
}

/// Each sign with its name, in the middle.
fn loose(id: &str, steps: &[(&str, &str)], cx: &App) -> AnyElement {
    let quiet = cx.theme().muted_foreground;
    let one = |(sign, name): &(&str, &str)| h_flex().flex_none().gap(px(6.)).child(self::sign(alone(sign).0, cx)).child(div().in_style(&style(text::SMALL, cx)).text_color(quiet).child(name.to_string()));
    let row = h_flex().relative().w_full().max_w(px(660.)).mx_auto().flex_wrap().justify_center().gap_x(px(16.)).gap_y(px(8.)).pt(gap(cx) * 2.).children(steps.iter().map(one)).children(probe(format!("{id}, its signs"), cx));
    spoken(id, steps, cx).w_full().min_w_0().child(row).into_any_element()
}

/// Between two bars.
const BETWEEN: f32 = 6.;

/// What a line of a round begins with.
pub const BARS: [&str; 7] = ["kept", "aside", "none", "best", "seen", "going", "wanted"];

/// The rounds beside each other, each as high as its number is beside the greatest, from zero.
fn bars(id: &str, lines: &[&str], cx: &App) -> Stateful<Div> {
    let look = &cx.global::<CurrentLook>().0;
    let (strong, quiet, good) = (hsla(look.color(token::COLOR_TEXT_PRIMARY)), hsla(look.color(token::COLOR_TEXT_SECONDARY)), hsla(look.color(token::COLOR_SUCCESS)));
    let (say, note) = (language(cx), style(text::NOTE, cx));
    let each: Vec<(&str, &str, &str)> = lines.iter().map(|line| { let (sign, rest) = step(line); let (number, called) = step(rest); (sign, number, called) }).collect();
    let as_number = |words: &str| words.parse::<f32>().unwrap_or_default().max(0.);
    let greatest = each.iter().map(|(_, number, _)| as_number(number)).fold(f32::MIN_POSITIVE, f32::max);
    let (high, line) = (body(cx) * 3.6, (body(cx) * 1.3).round());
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
        // (Wider than its bar, it goes out on both sides.)
        let called = h_flex().h(line).justify_center().in_style(&note).whitespace_nowrap().text_color(if is_best { strong } else { quiet }).child(called.to_string());
        let best = h_flex().h(line).justify_center().in_style(&note).whitespace_nowrap().text_color(strong).children(is_best.then(|| say.say(word::QUESTS_BEST)));
        v_flex().flex_1().min_w_0().max_w(px(64.)).justify_end().child(number).child(shape).child(called).child(best)
    };
    // Across at the height of its number, over the line with what each is called.
    let wanted = each.iter().find(|(sign, ..)| *sign == "wanted").map(|(_, number, _)| div().absolute().left_0().right_0().bottom(line * 2. + height(number)).h(px(0.)).border_b_1().border_dashed().border_color(strong.opacity(0.7)));
    let part = SharedString::from(format!("{id}, its rounds"));
    let shown = each.iter().filter(|(sign, ..)| *sign != "wanted");
    let row = h_flex().relative().items_end().gap(px(BETWEEN)).h(high + line * 3.).children(shown.map(bar)).children(wanted).children(probe(part.to_string(), cx));
    div().id(part).role(Role::Image).aria_label(each.iter().map(spoken).collect::<Vec<_>>().join("; ")).w_full().min_w_0().child(row)
}

// ── One of several, and how much ─────────────────────────────────────────

/// What a pick says, and whether it is the one shown.
pub struct Said {
    pub text: SharedString,
    pub about: Option<SharedString>,
    pub sign: Option<String>,
    pub place: Option<SharedString>,
    pub is_open: bool,
}

/// One of several things to look at: a chip, a page's name, or a line of its own.
pub fn pick(id: SharedString, said: Said, look: PickLook, call: Option<Call>, kept: &Typed, cx: &App) -> AnyElement {
    let colours = &cx.global::<CurrentLook>().0;
    let (ink, quiet, ring) = (hsla(colours.color(token::COLOR_TEXT_PRIMARY)), hsla(colours.color(token::COLOR_TEXT_SECONDARY)), hsla(colours.color(token::COLOR_ACCENT)));
    let (edge, fill, radius) = (cx.theme().border, cx.theme().muted, px(colours.size(token::RADIUS_SM)));
    let small = style(text::SMALL, cx);
    let spoken = [Some(said.text.to_string()), said.sign.as_deref().map(|sign| told(sign, cx).to_string()), said.about.as_ref().map(|about| about.to_string())].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let its_sign = said.sign.as_deref().map(|name| sign(name, cx));
    let about = said.about.clone().map(|about| div().flex_none().text_color(quiet).child(about));
    let base = h_flex().id(id.clone()).relative().in_style(&small).aria_label(spoken);
    let drawn = match look {
        PickLook::Chip => {
            let chip = base.flex_none().gap(px(6.)).px(px(9.)).py(px(3.)).rounded_full().border_1().border_color(if said.is_open { ink } else { edge });
            chip.when(said.is_open, |chip| chip.bg(fill)).children(its_sign).child(said.text).children(about)
        }
        PickLook::Tab => {
            // (The line under the one that is shown is there under each, and only seen under that.)
            let tab = base.flex_none().px(px(4.)).py(px(4.)).border_b_2().border_color(if said.is_open { ink } else { ink.opacity(0.) });
            tab.when(!said.is_open, |tab| tab.text_color(quiet)).child(said.text)
        }
        PickLook::Line => {
            let place = said.place.map(|place| div().flex_none().w(px(18.)).text_color(quiet).child(place));
            let words = div().flex_1().min_w_0().map(|words| if said.is_open { words } else { words.truncate() }).child(said.text);
            base.w_full().min_w_0().items_start().gap(px(9.)).py(px(3.)).px(px(4.)).rounded(radius).when(said.is_open, |line| line.bg(fill)).children(place).children(its_sign).child(words).children(about)
        }
    };
    let drawn = drawn.children(probe(format!("{id}, its words"), cx));
    let Some(call) = call else { return drawn.into_any_element() };
    let kept = kept.clone();
    let role = if look == PickLook::Tab { Role::Tab } else { Role::Button };
    drawn
        .role(role)
        .tab_index(0)
        .cursor_pointer()
        .hover(|drawn| drawn.bg(fill))
        .focus_visible(move |drawn| drawn.border_color(ring).bg(fill))
        // (A press of Enter on it is a click too.)
        .on_click(move |_: &ClickEvent, window, cx| crate::press(call.clone(), &kept, window, cx))
        .into_any_element()
}

/// How much of something there is, in one line, with a bar as long as its share.
#[allow(clippy::too_many_arguments)]
pub fn amount(id: SharedString, name: SharedString, about: Option<SharedString>, number: Option<SharedString>, share: Option<f32>, is_within: bool, look: AmountLook, cx: &App) -> AnyElement {
    const BAR: f32 = 64.;
    let colours = &cx.global::<CurrentLook>().0;
    let (quiet, colour) = (hsla(colours.color(token::COLOR_TEXT_SECONDARY)), hsla(colours.color(token::COLOR_ACCENT)));
    let small = style(text::SMALL, cx);
    let about = about.map(|about| div().min_w_0().in_style(&small).text_color(quiet).child(about));
    let named = h_flex().flex_1().min_w_0().flex_wrap().items_baseline().gap_x(px(6.)).child(div().min_w_0().child(name)).children(about);
    let number = number.map(|number| div().flex_none().min_w(px(48.)).text_right().text_color(quiet).child(number));
    let share = share.unwrap_or_default().clamp(0., 100.) / 100.;
    let bar = div().h(px(6.)).rounded_full().bg(colour);
    match look {
        AmountLook::Whole => {
            let line = h_flex().w_full().min_w_0().gap(px(9.)).child(named).children(number);
            let bar = div().w_full().h(px(6.)).rounded_full().bg(colour.opacity(0.18)).child(bar.w(relative(share)));
            v_flex().id(id).w_full().min_w_0().gap(px(6.)).child(line).child(bar).into_any_element()
        }
        AmountLook::Part => {
            let bar = div().flex_none().w(px(BAR)).flex().justify_end().children((!is_within).then(|| bar.w(px((BAR * share).max(2.)))));
            let line = h_flex().id(id).w_full().min_w_0().in_style(&small).gap(px(9.)).py(px(1.)).when(is_within, |line| line.pl(px(18.)).text_color(quiet));
            line.child(named).child(bar).children(number).into_any_element()
        }
    }
}
