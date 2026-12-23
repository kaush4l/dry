//! drawing.rs: what a drawing (SVG) costs to draw, told from its text before anything draws it. A
//! drawing is a model's, or a file's, and a few letters can ask for a great deal: a group that uses
//! another twice, which uses another twice, sixteen deep, is 65,000 shapes in 1 KB.
//!
//! ```text
//!   <svg …> ──► its elements ──► cost: each shape, and once more for all it points to ──► over MOST_SHAPES: a sentence
//!                    └─► the first one's size ──► over MOST_SIDE: the same drawing, made smaller
//! ```
//!
//! What is wrong with a drawing as such is left to the library that reads it.

use std::collections::BTreeMap;
use std::ops::Range;

/// The most shapes a drawing may come to, all it points to counted each time.
const MOST_SHAPES: u64 = 3_000;
/// The longest side of one, in its own units; GPUI draws it at twice that.
const MOST_SIDE: f64 = 1200.;
/// An element inside so many others is no drawing.
const DEEPEST: usize = 100;
/// What a filter and a mask cost beside a shape: each is drawn on a sheet of its own first.
const FILTER: u64 = 100;
const MASK: u64 = 25;
/// A marker in the middle of a line is drawn at each of its points.
const MARKER: u64 = 100;

struct Attribute<'a> {
    name: &'a str,
    /// Where it is written, its name and its value.
    at: Range<usize>,
    value: String,
}

struct Element<'a> {
    name: &'a str,
    /// The end of its name, where an attribute can be put.
    named_to: usize,
    attributes: Vec<Attribute<'a>>,
    inside: Vec<usize>,
}

/// Something an element points to, by its id.
struct Pointed {
    id: String,
    times: u64,
    /// It is for each shape inside as well: a group's fill is that of all it holds.
    is_for_all_inside: bool,
}

/// The drawing as it may be drawn, or why it costs too much.
pub fn bounded(drawing: &str) -> Result<String, String> {
    let (elements, styles) = elements(drawing)?;
    let ids: BTreeMap<&str, usize> = elements.iter().enumerate().rev().filter_map(|(at, element)| Some((element.given("id")?, at))).collect();
    // A style sheet can give any element a pattern: which ones, only the library knows.
    if pointed_in("", &styles).iter().any(|pointed| ids.get(pointed.id.as_str()).is_some_and(|at| !elements[*at].is_a_gradient())) {
        return Err("This drawing's <style> points to a part of it. Write that in the element itself.".to_string());
    }
    let mut costs = Costs { elements: &elements, ids: &ids, known: vec![None; elements.len()] };
    let shapes = costs.of(0, 0);
    if shapes > MOST_SHAPES {
        return Err(format!("This drawing comes to more than {MOST_SHAPES} shapes, with all it uses more than once: draw fewer."));
    }
    Ok(elements.first().map_or_else(|| drawing.to_string(), |first| made_smaller(drawing, first)))
}

impl Element<'_> {
    fn given(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|one| one.name == name).map(|one| one.value.as_str())
    }

    /// It has a colour for each spot, and no shapes.
    fn is_a_gradient(&self) -> bool {
        matches!(self.name, "linearGradient" | "radialGradient")
    }

    fn points_to(&self) -> Vec<Pointed> {
        let of = |one: &Attribute| match one.name {
            "href" => one.value.trim().strip_prefix('#').map(|id| Pointed { id: id.to_string(), times: 1, is_for_all_inside: false }).into_iter().collect(),
            "style" => one.value.split(';').filter_map(|part| part.split_once(':')).flat_map(|(name, value)| pointed_in(name.trim(), value)).collect(),
            name => pointed_in(name, &one.value),
        };
        self.attributes.iter().flat_map(of).collect()
    }
}

/// Every `url(#id)` in a value, as the property `name` means it.
fn pointed_in(name: &str, value: &str) -> Vec<Pointed> {
    let (times, is_for_all_inside) = match name.to_lowercase().as_str() {
        "filter" => (FILTER, false),
        "mask" | "clip-path" => (MASK, false),
        "marker" | "marker-mid" => (MARKER, true),
        _ => (1, true),
    };
    let ids = value.split("url(").skip(1).filter_map(|rest| rest.split(')').next()?.trim().trim_matches(['"', '\'']).trim().strip_prefix('#'));
    ids.map(|id| Pointed { id: id.to_string(), times, is_for_all_inside }).collect()
}

struct Costs<'a> {
    elements: &'a [Element<'a>],
    ids: &'a BTreeMap<&'a str, usize>,
    /// Nought while it is being counted: one that points to itself is the library's to refuse.
    known: Vec<Option<u64>>,
}

impl Costs<'_> {
    fn of(&mut self, at: usize, deep: usize) -> u64 {
        let elements = self.elements;
        let Some(element) = elements.get(at) else { return 0 };
        if deep > DEEPEST {
            return u64::MAX;
        }
        if let Some(known) = self.known[at] {
            return known;
        }
        self.known[at] = Some(0);
        let inside = element.inside.iter().fold(1_u64, |sum, inner| sum.saturating_add(self.of(*inner, deep + 1)));
        let (mut once, mut for_each) = (0_u64, 1_u64);
        for pointed in element.points_to() {
            let Some(to) = self.ids.get(pointed.id.as_str()).copied().filter(|to| !elements[*to].is_a_gradient()) else { continue };
            let cost = self.of(to, deep + 1).saturating_mul(pointed.times);
            let sum = if pointed.is_for_all_inside { &mut for_each } else { &mut once };
            *sum = sum.saturating_add(cost);
        }
        let cost = inside.saturating_mul(for_each).saturating_add(once);
        self.known[at] = Some(cost);
        cost
    }
}

// ── Its size ─────────────────────────────────────────────────────────────

fn made_smaller(drawing: &str, first: &Element) -> String {
    let Some((width, height)) = size(first).filter(|(width, height)| width.max(*height) > MOST_SIDE) else { return drawing.to_string() };
    let less = MOST_SIDE / width.max(height);
    // Without a view of its own, what is in it would be cut away, not made smaller.
    let view = if view_of(first).is_some() { String::new() } else { format!(" viewBox=\"0 0 {width} {height}\"") };
    let size = format!(" width=\"{}\" height=\"{}\"{view}", (width * less).ceil(), (height * less).ceil());
    let mut out = drawing.to_string();
    // From the end, so each place before stays right.
    for old in first.attributes.iter().rev().filter(|one| matches!(one.name, "width" | "height")) {
        out.replace_range(old.at.clone(), "");
    }
    out.insert_str(first.named_to, &size);
    out
}

/// As the library reads it: a side that is not said is the view's, in proportion to the other.
fn size(first: &Element) -> Option<(f64, f64)> {
    let view = view_of(first);
    let of = |name: &str, whole: Option<f64>| first.given(name).and_then(|said| length(said, whole));
    let (width, height) = (of("width", view.map(|view| view.0)), of("height", view.map(|view| view.1)));
    match (width, height, view) {
        (Some(width), Some(height), _) => Some((width, height)),
        (Some(width), None, Some(view)) => Some((width, view.1 * width / view.0)),
        (None, Some(height), Some(view)) => Some((view.0 * height / view.1, height)),
        (None, None, view) => view,
        _ => None,
    }
}

fn view_of(first: &Element) -> Option<(f64, f64)> {
    let numbers: Vec<f64> = first.given("viewBox")?.split([' ', ',', '\n', '\t']).filter_map(|number| number.parse().ok()).collect();
    match numbers[..] {
        [_, _, width, height] if width > 0. && height > 0. => Some((width, height)),
        _ => None,
    }
}

/// `40`, `40px`, `4cm`, or `50%` of the view.
fn length(said: &str, whole: Option<f64>) -> Option<f64> {
    let said = said.trim();
    let unit = said.trim_start_matches(|letter: char| !letter.is_ascii_alphabetic() && letter != '%');
    let number: f64 = said.strip_suffix(unit)?.trim().parse().ok()?;
    let one = match unit {
        "%" => whole? / 100.,
        "in" => 96.,
        "cm" => 96. / 2.54,
        "mm" => 96. / 25.4,
        "pt" => 96. / 72.,
        "pc" => 16.,
        "em" | "ex" => 12.,
        _ => 1.,
    };
    Some(number * one)
}

// ── Its elements ─────────────────────────────────────────────────────────

/// Every element in the order written, the first being the drawing; and the text of its style sheets.
fn elements(text: &str) -> Result<(Vec<Element<'_>>, String), String> {
    let (mut elements, mut styles, mut around, mut at): (Vec<Element>, String, Vec<usize>, usize) = (Vec::new(), String::new(), Vec::new(), 0);
    let after = |from: usize, end: &str| text[from..].find(end).map_or(text.len(), |found| from + found + end.len());
    while let Some(opens) = text[at..].find('<').map(|found| at + found) {
        let rest = &text[opens..];
        at = match rest {
            _ if rest.starts_with("<!--") => after(opens, "-->"),
            _ if rest.starts_with("<![CDATA[") => after(opens, "]]>"),
            _ if rest.starts_with("<?") => after(opens, "?>"),
            _ if rest.starts_with("<!") => after(opens, ">"),
            _ if rest.starts_with("</") => {
                around.pop();
                after(opens, ">")
            }
            _ => {
                let (element, end, is_closed) = element(text, opens);
                let place = elements.len();
                if let Some(holder) = around.last() {
                    let holder: &mut Element = &mut elements[*holder];
                    holder.inside.push(place);
                }
                let mut end = end;
                if element.name == "style" && !is_closed {
                    let closes = text[end..].find("</").map_or(text.len(), |found| end + found);
                    styles.push_str(&plain(&text[end..closes]));
                    end = closes;
                }
                elements.push(element);
                if !is_closed {
                    around.push(place);
                }
                if around.len() > DEEPEST {
                    return Err("This drawing has too many groups inside each other: draw it flatter.".to_string());
                }
                end
            }
        };
    }
    Ok((elements, styles))
}

/// One tag from its `<`: the element, where the tag ends, and whether it holds nothing.
fn element(text: &str, opens: usize) -> (Element<'_>, usize, bool) {
    let bytes = text.as_bytes();
    let run = |from: usize, is_in: &dyn Fn(u8) -> bool| from + bytes[from..].iter().take_while(|byte| is_in(**byte)).count();
    let is_space = |byte: u8| byte.is_ascii_whitespace();
    let is_name = |byte: u8| !byte.is_ascii_whitespace() && !b"/>=\"'<".contains(&byte);
    let named_to = run(opens + 1, &is_name);
    let mut element = Element { name: last_name(&text[opens + 1..named_to]), named_to, attributes: Vec::new(), inside: Vec::new() };
    let (mut at, mut is_closed) = (named_to, false);
    loop {
        at = run(at, &is_space);
        match bytes.get(at) {
            None => return (element, text.len(), is_closed),
            Some(b'>') => return (element, at + 1, is_closed),
            Some(b'/') => {
                is_closed = true;
                at += 1;
                continue;
            }
            Some(byte) if !is_name(*byte) => {
                at += 1;
                continue;
            }
            Some(_) => {}
        }
        let (begins, name_ends) = (at, run(at, &is_name));
        let equals = run(name_ends, &is_space);
        at = name_ends;
        if bytes.get(equals) != Some(&b'=') {
            continue;
        }
        let quoted = run(equals + 1, &is_space);
        let Some(quote) = bytes.get(quoted).copied().filter(|byte| b"\"'".contains(byte)) else { continue };
        let closes = run(quoted + 1, &|byte| byte != quote);
        at = (closes + 1).min(text.len());
        element.attributes.push(Attribute { name: last_name(&text[begins..name_ends]), at: begins..at, value: plain(&text[quoted + 1..closes]) });
    }
}

/// `href` of `xlink:href`.
fn last_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The words with each `&#35;` as the letter it stands for.
fn plain(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    let mut rest = words;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let letter = rest.find(';').and_then(|end| Some((letter(&rest[1..end])?, end)));
        let (letter, end) = letter.unwrap_or(('&', 0));
        out.push(letter);
        rest = &rest[end + 1..];
    }
    out + rest
}

fn letter(name: &str) -> Option<char> {
    match (name, name.strip_prefix("#x"), name.strip_prefix('#')) {
        ("amp", ..) => Some('&'),
        ("quot", ..) => Some('"'),
        ("apos", ..) => Some('\''),
        ("lt", ..) => Some('<'),
        ("gt", ..) => Some('>'),
        (_, Some(digits), _) => char::from_u32(u32::from_str_radix(digits, 16).ok()?),
        (_, None, Some(digits)) => char::from_u32(digits.parse().ok()?),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// Groups that each hold `two` pointing to the one before: 1 KB, and 2 to the power of `levels`.
    fn doubled(levels: usize, two: impl Fn(usize) -> String) -> String {
        let groups: String = (1..=levels).map(|level| format!("<g id='g{level}'>{}</g>", two(level - 1).repeat(2))).collect();
        format!("<svg viewBox='0 0 9 9'><defs><g id='g0'><rect width='1' height='1'/></g>{groups}</defs>{}</svg>", two(levels))
    }

    #[test]
    fn a_few_letters_that_come_to_thousands_of_shapes_are_refused() {
        let ways: [fn(usize) -> String; 4] = [
            |to| format!("<use href='#g{to}'/>"),
            |to| format!("<use xlink:href = \"&#35;g{to}\"/>"),
            |to| format!("<rect style='opacity:1; mask:url( \"#g{to}\" )'/>"),
            |to| format!("<g fill='url(#g{to})'><rect/></g>"),
        ];
        for way in ways {
            let drawing = doubled(16, way);
            assert!(drawing.len() < 2_500, "{}", drawing.len());
            assert!(bounded(&drawing).unwrap_err().contains("more than 3000 shapes"), "{drawing}");
        }
        assert!(bounded("<svg viewBox='0 0 9 9'><style>rect{fill:url(#p)}</style><pattern id='p'><rect/></pattern></svg>").unwrap_err().contains("<style>"));
        assert!(bounded(&"<g>".repeat(5_000)).unwrap_err().contains("inside each other"));
    }

    /// What a sketch does: an icon used forty times, a gradient for every bar, an arrow's head.
    #[test]
    fn a_plain_drawing_stays_as_it_was_written() {
        let icons = "<use href='#icon' x='4'/>".repeat(40);
        let bars = "<rect class='bar' fill='url(#light)' filter='none'/>".repeat(200);
        let drawing = format!("<svg viewBox='0 0 160 100'><style>.bar{{fill:url(#light)}}</style><!-- <use> --><defs><linearGradient id='light'><stop/></linearGradient><g id='icon'><circle/><path d='M0 0'/></g><marker id='head'><path/></marker><filter id='shade'><feOffset/><feGaussianBlur/></filter></defs>{icons}{bars}<g filter='url(#shade)'><rect/></g><line marker-end='url(#head)'/><text>a &lt; b &amp; c > d</text></svg>");
        assert_eq!(bounded(&drawing).unwrap(), drawing);
    }

    #[test]
    fn a_drawing_larger_than_is_drawn_is_made_smaller_and_shows_the_same() {
        let of = |tag: &str| bounded(&format!("<svg{tag}><rect/></svg>")).unwrap();
        assert_eq!(of(" viewBox='0 0 4800 2400'"), "<svg width=\"1200\" height=\"600\" viewBox='0 0 4800 2400'><rect/></svg>");
        assert_eq!(of(" width='4800px' height=\"2400\""), "<svg width=\"1200\" height=\"600\" viewBox=\"0 0 4800 2400\"  ><rect/></svg>");
        assert_eq!(of(" width='100cm' viewBox='0 0 2 1'"), "<svg width=\"1200\" height=\"600\"  viewBox='0 0 2 1'><rect/></svg>");
        assert_eq!(of(" width='100%' viewBox='0 0 800 600'"), "<svg width='100%' viewBox='0 0 800 600'><rect/></svg>");
        assert_eq!(of(""), "<svg><rect/></svg>");
    }
}
