//! graph.rs: cards and the arrows between them, drawn where `layout.rs` puts them. A drawing wider
//! than its place is made smaller, down to what can still be read; past that it is scrolled across.


use std::rc::Rc;

use dry_core::ui::word;
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, App, AppContext as _, Bounds, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _, PathBuilder, Pixels, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, point, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{Sizable as _, h_flex, v_flex};

use super::layout::{Arrow, Spot, Way, lay};
use crate::chat::ink::Ink;
use crate::components::Typed;
use crate::elements::{image, width_of};
use crate::text::{InStyle as _, TextStyle};

#[derive(Default)]
pub struct Card {
    pub title: String,
    /// Under the title: a field and what it is, or a step and what happens.
    pub lines: Vec<(String, String)>,
    /// A drawing over the title, an SVG.
    pub picture: Option<String>,
    /// Its lines change while it is looked at: each stays one line, and the card as large as it is.
    pub is_live: bool,
    /// It does something now, whatever the arrows say.
    pub is_awake: bool,
}

pub struct Line {
    pub from: usize,
    pub to: usize,
    pub words: String,
    pub number: Option<usize>,
}

pub struct Drawing {
    pub cards: Vec<Card>,
    pub lines: Vec<Line>,
    /// The number of the line that is happening.
    pub marked: Option<usize>,
}

/// A line of words' height, in its letters' size.
const HIGH: f32 = 1.4;
const INSET: (f32, f32) = (12., 8.);
/// Words are broken past this.
const WIDEST_CARD: f32 = 190.;
const WIDEST_WORDS: f32 = 92.;
/// How high a card's drawing is.
const PICTURE: f32 = 64.;
const SMALLEST: f32 = 0.8;
const LARGEST: f32 = 1.8;

/// How a drawing is looked at: how wide its place is, and how large the person made it.
#[derive(Default)]
struct Sight {
    width: f32,
    zoom: Option<f32>,
    across: ScrollHandle,
    /// What it was moved to last, so that the person can move it on from there.
    led_to: Option<Led>,
}

/// What is happening, and how large and in how wide a place it is drawn.
type Led = (Option<usize>, Vec<bool>, [i32; 2]);

/// How far a drawing wider than its place is moved for what is happening to stand in the middle of it.
fn led(spots: &[(f32, f32)], whole: f32, place: f32) -> f32 {
    let from = spots.iter().map(|(left, _)| *left).fold(f32::MAX, f32::min);
    let to = spots.iter().map(|(left, wide)| left + wide).fold(0., f32::max);
    ((from + to - place) / 2.).clamp(0., (whole - place).max(0.))
}

/// How large a card's title and the words are, at no zoom, in px.
#[derive(Clone, Copy)]
struct Sizes {
    title: f32,
    words: f32,
}

/// A card or an arrow's words with its lines broken, at the size they are drawn at.
struct Set {
    title: Vec<String>,
    /// Each line: the name it begins with, and what comes after.
    lines: Vec<(String, String)>,
    size: (f32, f32),
}

pub fn draw(id: &str, drawing: &Drawing, kept: &mut Typed, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let sizes = Sizes { title: ink.label.size.map_or(0., f32::from), words: ink.note.size.map_or(0., f32::from) };
    let sight: Entity<Sight> = kept.get_or_make(&format!("{id}, its sight"), || cx.new(|_| Sight::default()));
    let cards: Vec<Set> = drawing.cards.iter().map(|card| set_card(card, sizes, window, cx)).collect();
    let words: Vec<Set> = drawing.lines.iter().map(|line| set_words(line, sizes.words, window, cx)).collect();
    let boxes: Vec<(f32, f32)> = cards.iter().map(|card| card.size).collect();
    let arrows: Vec<Arrow> = drawing.lines.iter().zip(&words).map(|(line, words)| Arrow { from: line.from, to: line.to, words: words.size }).collect();
    let laid = Rc::new(lay(&boxes, &arrows));
    // Room at the edges, so no line's thickness is cut.
    let (width, height) = (laid.width + 4., laid.height + 4.);
    let place = sight.read(cx).width;
    let fits = if place > 0. { (place / width).clamp(SMALLEST, 1.) } else { 1. };
    let zoom = sight.read(cx).zoom.unwrap_or(fits);
    let marked = drawing.marked;
    let is_marked = |line: &Line| marked.is_some() && line.number == marked;
    let ends: Vec<usize> = drawing.lines.iter().filter(|line| is_marked(line)).flat_map(|line| [line.from, line.to]).collect();

    let marks: Vec<bool> = drawing.lines.iter().map(is_marked).collect();
    let (soft, accent) = (ink.soft.opacity(0.7), ink.accent);
    let ways = laid.clone();
    let lines = canvas(|_, _, _| {}, move |bounds, _, window, _| {
        // The marked one last, over the others.
        for on in [false, true] {
            for (way, _) in ways.arrows.iter().zip(&marks).filter(|(_, marked)| **marked == on) {
                paint(way, bounds, zoom, if on { accent } else { soft }, if on { 2.2 } else { 1.4 }, window);
            }
        }
    });
    let pictures: Vec<Option<AnyElement>> = drawing.cards.iter().map(|card| {
        let drawn = super::fitted(card.picture.as_deref()?, (WIDEST_CARD * zoom, PICTURE * zoom));
        Some(image(format!("{id}, the picture of {}", card.title).into(), &drawn, None, kept, window, cx))
    }).collect();
    let (title, note) = (ink.label.times(zoom, HIGH), ink.note.times(zoom, HIGH));
    let boxes = cards.iter().zip(&laid.boxes).zip(pictures).enumerate().map(|(at, ((card, spot), picture))| {
        let is_at_an_end = drawing.cards[at].is_awake || ends.contains(&at) || (marked.is_some() && drawing.cards[at].lines.iter().any(|(number, _)| Some(number.as_str()) == marked.map(|marked| marked.to_string()).as_deref()));
        at_its_spot(spot, zoom).rounded(px(8. * zoom)).border_1().border_color(if is_at_an_end { ink.accent } else { ink.line }).bg(if is_at_an_end { ink.picked } else { ink.surface }).justify_center().when(card.lines.is_empty(), |one| one.items_center()).px(px(INSET.0 * zoom)).children(picture.map(|picture| h_flex().flex_none().h(px(PICTURE * zoom)).w_full().justify_center().overflow_hidden().child(picture))).children(card.title.iter().map(|line| words_line(line, &title))).children(card.lines.iter().map(|(name, what)| h_flex().child(words_line(name, &note)).child(words_line(what, &note).text_color(ink.soft))))
    });
    let told = words.iter().zip(&laid.arrows).zip(&drawing.lines).filter(|((words, _), _)| !words.title.is_empty()).map(|((words, way), line)| {
        at_its_spot(&way.words, zoom).items_center().bg(ink.back).text_color(if is_marked(line) { ink.accent } else { ink.ink }).children(words.title.iter().map(|line| words_line(line, &note)))
    });
    let page = div().relative().flex_none().w(px(width * zoom)).h(px(height * zoom)).child(lines.absolute().inset_0()).children(boxes).children(told);
    let measured = sight.clone();
    let measure = canvas(
        move |bounds, window, cx| {
            let now = f32::from(bounds.size.width);
            if (measured.read(cx).width - now).abs() > 1. {
                measured.update(cx, |sight, _| sight.width = now);
                // Drawn again, now that it is known how wide its place is.
                window.refresh();
            }
        },
        |_, _, _, _| {},
    );
    let is_wider = place > 0. && width * zoom > place + 1.;
    // Who is awake; else the ends of the arrow that is marked.
    let awake: Vec<bool> = drawing.cards.iter().map(|card| card.is_awake).collect();
    let happens: Vec<(f32, f32)> = laid.boxes.iter().enumerate().filter(|(at, _)| if awake.contains(&true) { awake[*at] } else { ends.contains(at) }).map(|(_, spot)| ((spot.x + 2.) * zoom, spot.width * zoom)).collect();
    let across = sight.read(cx).across.clone();
    let leads = Some((marked, awake, [place, zoom * 100.].map(|number| number as i32)));
    if is_wider && !happens.is_empty() && sight.read(cx).led_to != leads {
        across.set_offset(point(px(-led(&happens, width * zoom, place)), px(0.)));
        sight.update(cx, |sight, _| sight.led_to = leads);
    }
    let scrolled = h_flex().id(SharedString::from(format!("{id}, across"))).w_full().overflow_x_scroll().track_scroll(&across).when(!is_wider, |row| row.justify_center()).child(page);
    let closer = |name: &'static str, label: &'static str, says, to: Option<f32>| {
        let sight = sight.clone();
        Button::new(SharedString::from(format!("{id}, {name}"))).label(label).accessibility_label(ink.say.say(says)).xsmall().ghost().on_click(move |_, window, cx| {
            sight.update(cx, |sight, _| sight.zoom = to);
            window.refresh();
        })
    };
    let zooms = h_flex().w_full().justify_end().gap(ink.gap[0]).child(closer("smaller", "−", word::CANVAS_SMALLER, Some((zoom / 1.2).max(SMALLEST / 1.5)))).child(closer("larger", "+", word::CANVAS_LARGER, Some((zoom * 1.2).min(LARGEST)))).child(closer("whole", ink.say.say(word::CANVAS_FIT), word::CANVAS_FIT, None));
    v_flex().relative().w_full().min_w_0().gap(ink.gap[0]).child(measure.absolute().inset_0()).child(zooms).child(scrolled).into_any_element()
}

fn at_its_spot(spot: &Spot, zoom: f32) -> gpui::Div {
    v_flex().absolute().left(px((spot.x + 2.) * zoom)).top(px((spot.y + 2.) * zoom)).w(px(spot.width * zoom)).h(px(spot.height * zoom))
}

fn words_line(words: &str, style: &TextStyle) -> gpui::Div {
    div().flex_none().in_style(style).whitespace_nowrap().child(words.to_string())
}

fn set_card(card: &Card, sizes: Sizes, window: &Window, cx: &App) -> Set {
    let (title, mut wide) = broken(&card.title, WIDEST_CARD, sizes.title * 1.06, window, cx);
    let mut lines = Vec::new();
    for (name, what) in &card.lines {
        if card.is_live {
            let name = cut(name, WIDEST_CARD, sizes.words, window, cx);
            let left = WIDEST_CARD - width_of(&name, px(sizes.words), window, cx);
            let what = if what.is_empty() { String::new() } else { cut(&format!("\u{a0}\u{a0}{}", what.replace(' ', "\u{a0}")), left, sizes.words, window, cx) };
            lines.push((name, what));
            continue;
        }
        let whole = if what.is_empty() { name.clone() } else { format!("{name}  {what}") };
        let (broken, this) = broken(&whole, WIDEST_CARD, sizes.words, window, cx);
        wide = wide.max(this);
        lines.extend(broken.into_iter().enumerate().map(|(at, line)| match line.strip_prefix(name.as_str()).filter(|_| at == 0) {
            // (A space at a line's end is not drawn, so the gap stands before what follows.)
            Some(what) => (name.clone(), what.replace(' ', "\u{a0}")),
            None => (String::new(), line),
        }));
    }
    if card.is_live {
        wide = WIDEST_CARD;
    }
    let picture = if card.picture.is_some() { PICTURE } else { 0. };
    let high = (title.len() as f32 * sizes.title + lines.len() as f32 * sizes.words) * HIGH + picture;
    Set { title, lines, size: ((wide + 2. * INSET.0 + 4.).max(84.), high + 2. * INSET.1) }
}

fn set_words(line: &Line, size: f32, window: &Window, cx: &App) -> Set {
    let words = [line.number.map(|number| number.to_string()).unwrap_or_default(), line.words.clone()].iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<_>>().join(". ");
    let (title, wide) = broken(&words, WIDEST_WORDS, size, window, cx);
    let size = if words.is_empty() { (10., 0.) } else { (wide + 8., title.len() as f32 * size * HIGH) };
    Set { title: if words.is_empty() { Vec::new() } else { title }, lines: Vec::new(), size }
}

/// Words on as many lines as they need, and how wide the widest is. One word wider than a line has a
/// line of its own.
fn broken(words: &str, most: f32, size: f32, window: &Window, cx: &App) -> (Vec<String>, f32) {
    let wide = |line: &str| width_of(line, px(size), window, cx);
    let mut lines: Vec<String> = Vec::new();
    for word in words.split(' ') {
        match lines.last_mut() {
            Some(line) if wide(&format!("{line} {word}")) <= most => *line += &format!(" {word}"),
            _ => lines.push(word.to_string()),
        }
    }
    let widest = lines.iter().map(|line| wide(line)).fold(0., f32::max);
    (lines, widest.ceil())
}

/// As much of the words as one line has room for.
fn cut(words: &str, most: f32, size: f32, window: &Window, cx: &App) -> String {
    let wide = |words: &str| width_of(words, px(size), window, cx);
    // (Counted first: to measure a line of thousands takes long, and none has room for them.)
    let mut kept: Vec<char> = words.chars().take(120).collect();
    if kept.len() == words.chars().count() && wide(words) <= most {
        return words.to_string();
    }
    while !kept.is_empty() && wide(&(kept.iter().collect::<String>() + "…")) > most {
        kept.pop();
    }
    kept.into_iter().collect::<String>() + "…"
}

/// The line from point to point, bent only between rows, and the head at its end.
fn paint(way: &Way, bounds: Bounds<Pixels>, zoom: f32, colour: gpui::Hsla, thick: f32, window: &mut Window) {
    const HEAD: f32 = 7.;
    let at = |(x, y): (f32, f32)| point(bounds.left() + px((x + 2.) * zoom), bounds.top() + px((y + 2.) * zoom));
    let [first, .., before, last] = way.points[..] else { return };
    let down = if last.1 >= before.1 && last.1 > first.1 { 1. } else { -1. };
    let mut line = PathBuilder::stroke(px(thick));
    line.move_to(at(first));
    // It ends in the head's middle, or a thick line shows past its tip.
    let end = (last.0, last.1 - down * HEAD * 0.7);
    let points: Vec<(f32, f32)> = way.points[1..way.points.len() - 1].iter().copied().chain([end]).collect();
    let mut from = first;
    for to in points {
        let half = (to.1 - from.1) / 2.;
        match (to.0 - from.0).abs() < 0.5 {
            true => line.line_to(at(to)),
            false => line.cubic_bezier_to(at(to), at((from.0, from.1 + half)), at((to.0, to.1 - half))),
        }
        from = to;
    }
    let mut head = PathBuilder::fill();
    head.move_to(at(last));
    head.line_to(at((last.0 - HEAD * 0.62, last.1 - down * HEAD)));
    head.line_to(at((last.0 + HEAD * 0.62, last.1 - down * HEAD)));
    head.close();
    // (One with no length has no path, and nothing to show.)
    for path in [line.build(), head.build()].into_iter().flatten() {
        window.paint_path(path, colour);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn a_drawing_wider_than_its_place_is_moved_to_what_happens_and_never_past_its_ends() {
        assert_eq!(led(&[(400., 200.)], 1000., 300.), 350.);
        assert_eq!((led(&[(0., 100.)], 1000., 300.), led(&[(900., 100.)], 1000., 300.)), (0., 700.));
        assert_eq!(led(&[(100., 100.), (500., 100.)], 1000., 300.), 200., "between the two ends of an arrow");
        assert_eq!(led(&[(100., 100.)], 200., 300.), 0.);
    }
}
