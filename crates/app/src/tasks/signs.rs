//! signs.rs: the elements `pick` and `amount` (`ui/elements/`): the sign of how something stands, one of several things
//! to look at, and how much there is of something. Where one stands on the map is `map.rs`'s.

use dry_core::id as token;
use dry_core::ui::{AmountLook, Call, Icon, PickLook, icon, word};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, ClickEvent, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Role, SharedString, StatefulInteractiveElement, Styled, div, px, relative};
use gpui_component::{ActiveTheme, h_flex, v_flex};

use crate::bridge::{CurrentLook, hsla};
use crate::chat::ink::language;
use crate::components::Typed;
use crate::elements::{body, probe};
use crate::text::{self, InStyle as _, style};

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
        "seen" => word::QUESTS_SIGN_SEEN,
        _ => word::QUESTS_SIGN_NEXT,
    }
}

/// How wide a sign is.
pub fn across(cx: &App) -> Pixels {
    (body(cx) * 1.1).round()
}

/// Each sign has a form of its own, so that none is told by its colour alone.
pub fn sign(name: &str, cx: &App) -> Div {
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
        "seen" => alone(icon::SEEN, quiet),
        "untried" => ring(quiet).child(drawn(icon::NOT_TRIED, quiet, size * 0.65)),
        "left" => ring(quiet.opacity(0.6)).child(drawn(icon::LEFT_OUT, quiet, size * 0.65)),
        "off" => ring(quiet).child(div().size(size * 0.32).bg(quiet)),
        "stuck" => ring(colour(token::COLOR_ERROR)).child(drawn(icon::STUCK, colour(token::COLOR_ERROR), size * 0.65)),
        _ => ring(quiet.opacity(0.6)),
    }
}

// ── One of several, and how much ─────────────────────────────────────────

/// The least room a name keeps beside what is said of it; with less that has a line of its own under it.
pub const LEAST: f32 = 140.;

/// What a pick says, and whether it is the one shown.
pub struct Said {
    pub text: SharedString,
    pub about: Option<SharedString>,
    pub sign: Option<String>,
    /// Whether what stands under it is shown; none: nothing does.
    pub fold: Option<bool>,
    pub deep: f32,
    pub is_open: bool,
}

/// One of several things to look at: a chip, a page's name, a line of its own, or a call and what it gave.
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
            let tab = base.flex_none().px(px(2.)).py(px(4.)).border_b_2().border_color(if said.is_open { ink } else { ink.opacity(0.) });
            tab.when(!said.is_open, |tab| tab.text_color(quiet)).child(said.text)
        }
        PickLook::Line => {
            // (One of a tree with nothing to say of it is quiet; and that somebody opened it is said after its name, so
            // that the names stand under each other.)
            let is_plain = said.deep == 0. && said.about.is_none() && said.sign.is_none();
            let is_quiet = said.deep > 0. && said.about.is_none() && said.fold.is_none();
            let (before, after) = if said.sign.as_deref() == Some("seen") { (None, its_sign) } else { (its_sign, None) };
            let words = div().min_w_0().when(is_quiet, |words| words.text_color(quiet)).map(|words| if said.is_open || is_plain { words } else { words.truncate() }).child(said.text);
            let words = h_flex().flex_1().min_w(px(LEAST)).gap(px(8.)).child(words).children(after);
            let fold = said.fold.map(|is_open| text::sign(if is_open { icon::OPEN } else { icon::CLOSED }).size(body(cx) * 0.9).text_color(quiet));
            let deep = px(said.deep * 16.);
            base.w_full().min_w_0().items_center().gap(px(8.)).py(px(3.)).pl(px(4.) + deep).pr(px(4.)).rounded(radius).when(said.is_open, |line| line.bg(fill)).children(fold).children(before).child(h_flex().flex_1().min_w_0().flex_wrap().gap_x(px(8.)).child(words).children(about))
        }
        PickLook::Code => {
            // What it gave is told by its colour only where it went wrong.
            let has_failed = said.sign.as_deref() == Some("failed");
            let error = hsla(colours.color(token::COLOR_ERROR));
            let gave = said.about.clone().map(|about| div().flex_none().max_w(relative(0.45)).truncate().text_color(if has_failed { error } else { quiet }).child(about));
            let words = div().flex_1().min_w_0().truncate().child(said.text);
            base.in_style(&style(text::NOTE_CODE, cx)).w_full().min_w_0().items_center().gap(px(10.)).py(px(3.)).px(px(4.)).rounded(radius).when(said.is_open, |line| line.bg(fill)).child(words).children(gave)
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
    let has_bar = share.is_some() && !is_within;
    let share = share.unwrap_or_default().clamp(0., 100.) / 100.;
    let bar = div().h(px(6.)).rounded_full().bg(colour);
    match look {
        AmountLook::Whole => {
            let line = h_flex().w_full().min_w_0().gap(px(9.)).child(named).children(number);
            let bar = div().w_full().h(px(6.)).rounded_full().bg(colour.opacity(0.18)).child(bar.w(relative(share)));
            v_flex().id(id).w_full().min_w_0().gap(px(6.)).child(line).child(bar).into_any_element()
        }
        AmountLook::Part => {
            let bar = div().flex_none().w(px(BAR)).flex().justify_end().children(has_bar.then(|| bar.w(px((BAR * share).max(2.)))));
            let line = h_flex().id(id).w_full().min_w_0().in_style(&small).gap(px(9.)).py(px(1.)).when(is_within, |line| line.pl(px(18.)).text_color(quiet));
            line.child(named).child(bar).children(number).into_any_element()
        }
    }
}
