//! canvas.rs: the design canvas as the app draws it (`chat::canvas`): a design the person looks at,
//! walks through and speaks about, before it is code.
//!
//! ```text
//!   KINDS, one row a kind: its name · what the model writes · is it right? · its steps · how it is drawn
//!      mockup   canvas/mockup.rs    screens of a reply's elements; a button may show another
//!      flow     canvas/flow.rs    ┐
//!      objects  canvas/objects.rs ┴► canvas/graph.rs draws what canvas/layout.rs lays out
//!      story    canvas/story.rs   ┘ over what the agent does, moment by moment (canvas/run.rs)
//!      drawing  an SVG the model writes, through pictures.rs
//!      picture  a picture by its address; a model that makes pictures fills this one
//! ```
//!
//! A later kind is one more row. What the person says of a part goes to the agent as words that name
//! the part, and the screen or step they were at.

mod flow;
mod graph;
mod layout;
mod mockup;
mod objects;
pub mod run;
mod story;

use std::sync::Arc;

use chat::canvas::{Canvases, Kind, Kinds, Part};
use dry_core::ui::reply::Picture;
use dry_core::ui::{measure, word};
use gpui::{AnyElement, App, AppContext as _, Entity, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, div};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Disableable as _, Sizable as _, h_flex, v_flex};

use run::Run;

use crate::chat::CHAT_PAGE;
use crate::chat::ink::Ink;
use crate::components::Typed;
use crate::elements;
use crate::genui::OnSay;

type Draw = fn(&str, &Part, &Run, &mut Typed, &Ink, &mut Window, &mut App) -> AnyElement;

struct Row {
    kind: Kind,
    check: fn(&str) -> Result<(), String>,
    step: fn(&str, &str) -> Result<String, String>,
    /// Where the person is, as a remark names it; the words are empty while they walked nowhere.
    at: fn(&str, &str, &Run) -> Option<String>,
    draw: Draw,
}

const KINDS: [Row; 6] = [
    Row {
        kind: Kind { name: "mockup", writes: "the app that is to be, drawn with the elements a reply may hold, for the person to press. Each screen is a line `## list`, then its elements; `- shows: add` in a button goes to the screen add.", is_made_as_a_picture: false },
        check: mockup::check,
        step: mockup::step,
        at: |text, walked, _| mockup::at(text, walked),
        draw: mockup::draw,
    },
    Row {
        kind: Kind { name: "flow", writes: "boxes and arrows, for the life of a request or for states: a line for each step, in the order they happen, `person -> page: adds an expense`.", is_made_as_a_picture: false },
        check: flow::check,
        step: flow::step,
        at: |text, walked, _| flow::at(text, walked),
        draw: flow::draw,
    },
    Row {
        kind: Kind { name: "objects", writes: "what is kept: each thing's name on a line of its own, then its fields, `- name: text`. A field that is another thing is written `- owner: -> Person`.", is_made_as_a_picture: false },
        check: objects::check,
        step: no_steps,
        at: |_, _, _| None,
        draw: objects::draw,
    },
    Row {
        kind: Kind { name: "story", writes: "a storyboard of what you do, that follows your real run: `## cast` with who is in it, then scenes, each with `- when: acts`. The skill story has the values and an example.", is_made_as_a_picture: false },
        check: story::check,
        step: no_steps,
        at: story::at,
        draw: story::draw,
    },
    Row {
        kind: Kind { name: "drawing", writes: "an SVG of yours, `<svg viewBox='0 0 160 100'>…</svg>`, for what none of the others shows.", is_made_as_a_picture: false },
        check: check_drawing,
        step: no_steps,
        at: |_, _, _| None,
        draw: draw_drawing,
    },
    Row {
        kind: Kind { name: "picture", writes: "a picture by its address, `data:image/png;base64,…`, or by its path in your folder.", is_made_as_a_picture: true },
        check: check_picture,
        step: no_steps,
        at: |_, _, _| None,
        draw: draw_picture,
    },
];

fn row(kind: &str) -> Result<&'static Row, String> {
    const ROWS: &[Row] = &KINDS;
    ROWS.iter().find(|row| row.kind.name == kind).ok_or_else(|| format!("{kind}: no such kind of part (there are: {})", ROWS.iter().map(|row| row.kind.name).collect::<Vec<_>>().join(", ")))
}

struct Drawn;

impl Kinds for Drawn {
    fn kinds(&self) -> Vec<Kind> {
        KINDS.iter().map(|row| row.kind.clone()).collect()
    }
    fn check(&self, kind: &str, text: &str) -> Result<(), String> {
        (row(kind)?.check)(text)
    }
    fn step(&self, kind: &str, text: &str, step: &str) -> Result<String, String> {
        (row(kind)?.step)(text, step)
    }
}

/// What the canvases of one page share with its agents.
pub fn canvases() -> Arc<Canvases> {
    Canvases::new(Arc::new(Drawn))
}

fn no_steps(_: &str, _: &str) -> Result<String, String> {
    Err("only a flow and a mockup have steps".to_string())
}

// ── Pictures ─────────────────────────────────────────────────────────────

/// A drawing is a model's, so it is trusted with nothing: no script, no page inside it, nothing from
/// anywhere else (`pictures::drawable` refuses another picture in it).
fn check_drawing(text: &str) -> Result<(), String> {
    let text = text.trim();
    if !text.starts_with("<svg") || !text.ends_with("</svg>") {
        return Err("a drawing is one `<svg viewBox='0 0 160 100'>…</svg>`, and nothing round it".to_string());
    }
    let small = text.to_lowercase();
    for (written, what) in [("<script", "a script"), ("<foreignobject", "a page inside it"), ("javascript:", "a script"), ("@import", "a style from elsewhere"), ("<a ", "a link")] {
        if small.contains(written) {
            return Err(format!("this drawing has {what}, which the app does not take"));
        }
    }
    let names_elsewhere = |mark: &str| small.split(mark).skip(1).any(|rest| !rest.trim_start_matches(['=', ' ', '"', '\'', '(']).starts_with('#'));
    if names_elsewhere("href") || names_elsewhere("url(") {
        return Err("this drawing names something outside itself, which the app does not open".to_string());
    }
    let tag = text.split('>').next().unwrap_or_default();
    if !tag.contains("viewBox") && !(tag.contains(" width") && tag.contains(" height")) {
        return Err("this drawing says no size: give it a viewBox='0 0 160 100'".to_string());
    }
    crate::pictures::drawn(text)
}

fn check_picture(text: &str) -> Result<(), String> {
    let text = text.trim();
    let is_a_file = !text.contains(':') && [".png", ".jpg", ".jpeg"].iter().any(|end| text.to_lowercase().ends_with(end));
    if is_a_file {
        return Ok(());
    }
    match Picture::of(text)? {
        // The app asks no address a model gives it; a reply's `image` waits for a press.
        Picture::Web { .. } => Err("a picture on the web is not opened here: put it in your folder and give its path".to_string()),
        _ => Ok(()),
    }
}

/// A drawing says how its parts stand to each other, in units of its own: it is drawn as wide as a
/// mockup is, unless it says a width.
fn draw_drawing(id: &str, part: &Part, run: &Run, kept: &mut Typed, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let wide = f32::from(elements::measured_px(measure::CHAT_MOCKUP, cx));
    let part = Part { text: as_wide(&part.text, wide), ..part.clone() };
    draw_picture(id, &part, run, kept, ink, window, cx)
}

fn as_wide(drawing: &str, wide: f32) -> String {
    let drawing = drawing.trim();
    match units(drawing) {
        Some((width, height)) => drawing.replacen("<svg", &format!("<svg width='{wide}' height='{}'", (wide * height / width).round()), 1),
        None => drawing.to_string(),
    }
}

/// How wide and high it is in its own units; none for one that says a width itself.
fn units(drawing: &str) -> Option<(f32, f32)> {
    let (tag, _) = drawing.split_once('>').filter(|(tag, _)| !tag.contains(" width"))?;
    seen(tag)
}

/// The part of itself a drawing shows: the last two numbers of its viewBox.
fn seen(tag: &str) -> Option<(f32, f32)> {
    let units: Vec<f32> = said(tag, "viewBox")?.1.split([' ', ',']).filter_map(|unit| unit.parse().ok()).collect();
    match units[..] {
        [_, _, width, height] if width > 0. && height > 0. => Some((width, height)),
        _ => None,
    }
}

/// What the tag says of this, and where it does.
fn said<'a>(tag: &'a str, name: &str) -> Option<(std::ops::Range<usize>, &'a str)> {
    let from = tag.match_indices(name).map(|(at, _)| at).find(|at| tag[..*at].ends_with(char::is_whitespace) && tag[at + name.len()..].trim_start().starts_with('='))?;
    let opens = from + tag[from..].find(['"', '\''])?;
    let quote = tag[opens..].chars().next()?;
    let closes = opens + 1 + tag[opens + 1..].find(quote)?;
    Some((from..closes + 1, &tag[opens + 1..closes]))
}

/// The drawing as large as fits in this room, whatever size it says it has.
fn fitted(drawing: &str, (width, height): (f32, f32)) -> String {
    let drawing = drawing.trim();
    let Some((tag, rest)) = drawing.split_once('>') else { return drawing.to_string() };
    let number = |name: &str| said(tag, name)?.1.trim_end_matches("px").parse::<f32>().ok().filter(|number| *number > 0.);
    let own = number("width").zip(number("height"));
    let Some((across, down)) = seen(tag).or(own) else { return drawing.to_string() };
    let mut tag = tag.to_string();
    if seen(&tag).is_none() {
        tag = tag.replacen("<svg", &format!("<svg viewBox='0 0 {across} {down}'"), 1);
    }
    for name in ["width", "height"] {
        if let Some((at, _)) = said(&tag, name) {
            tag.replace_range(at, "");
        }
    }
    let wide = width.min(height * across / down);
    format!("{}>{rest}", tag.replacen("<svg", &format!("<svg width='{wide}' height='{}'", (wide * down / across).round()), 1))
}

fn draw_picture(id: &str, part: &Part, _: &Run, kept: &mut Typed, _: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let source = part.carries.as_deref().unwrap_or(part.text.trim());
    elements::image(format!("{id}, its picture").into(), source, None, kept, window, cx)
}

// ── The canvas ───────────────────────────────────────────────────────────

/// Where the person is in a part: a screen's name, a step's number, or nowhere yet. The model's own
/// step begins it again.
fn walked(id: &str, part: &Part, kept: &mut Typed, cx: &mut App) -> Entity<String> {
    let step = part.step.clone().unwrap_or_default();
    kept.get_or_make_from(&format!("{id}, where"), &step, || cx.new(|_| step.clone()))
}

/// Every part, one under another, as wide as the place it is given. `on_say`: says to the agent what
/// the person writes about a part; none while it works, when it can be told nothing. `run`: what the agent
/// does, or did last.
pub fn draw(parts: &[Part], run: &Run, kept: &mut Typed, on_say: Option<OnSay>, window: &mut Window, cx: &mut App) -> AnyElement {
    let ink = Ink::of(cx);
    let one = |part: &Part| {
        let id = format!("{CHAT_PAGE}/canvas/{}", part.name);
        let drawn = checked(&id, part, kept, cx).and_then(|()| Ok((row(&part.kind)?.draw)(&id, part, run, kept, &ink, window, cx)));
        // (Its file can be changed by hand, so what is in it may be wrong.)
        let drawn = drawn.unwrap_or_else(|why| ink.note(why).text_color(ink.warn).into_any_element());
        let note = note(&id, part, run, kept, on_say.clone(), &ink, window, cx);
        v_flex().flex_shrink_0().w_full().min_w_0().gap(ink.gap[1]).child(ink.heading(part.name.clone())).child(drawn).child(note)
    };
    let parts: Vec<_> = parts.iter().map(one).collect();
    v_flex().w_full().min_w_0().gap(ink.gap[2] * 1.5).children(parts).into_any_element()
}

/// Whether it can be drawn: found out once for each text, since a drawing is drawn to know it.
fn checked(id: &str, part: &Part, kept: &mut Typed, cx: &mut App) -> Result<(), String> {
    let of = format!("{}\n{}", part.kind, part.text);
    kept.get_or_make_from(&format!("{id}, its check"), &of, || cx.new(|_| Drawn.check(&part.kind, &part.text))).read(cx).clone()
}

/// A remark on one part: its box, and what is said round it.
struct Note {
    input: Entity<InputState>,
    /// The part, and where the person is in it.
    on: String,
    on_say: Option<OnSay>,
}

impl Note {
    fn send(note: &Entity<Note>, window: &mut Window, cx: &mut App) {
        let (input, on, on_say) = {
            let note = note.read(cx);
            (note.input.clone(), note.on.clone(), note.on_say.clone())
        };
        let words = input.read(cx).value().trim().to_string();
        let Some(on_say) = on_say.filter(|_| !words.is_empty()) else { return };
        input.update(cx, |input, cx| input.set_value("", window, cx));
        on_say(format!("On the canvas, {on}: {words}"), window, cx);
    }
}

#[expect(clippy::too_many_arguments, reason = "what a remark is on, and what draws its box")]
fn note(id: &str, part: &Part, run: &Run, kept: &mut Typed, on_say: Option<OnSay>, ink: &Ink, window: &mut Window, cx: &mut App) -> AnyElement {
    let at = walked(id, part, kept, cx).read(cx).clone();
    let at = row(&part.kind).ok().and_then(|row| (row.at)(&part.text, &at, run));
    let on = [Some(format!("the part {}", part.name)), at].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let note: Entity<Note> = kept.get_or_make(&format!("{id}, a note"), || {
        let input = cx.new(|cx| InputState::new(window, cx));
        let note = cx.new(|_| Note { input: input.clone(), on: String::new(), on_say: None });
        let sent = note.downgrade();
        window.subscribe(&input, cx, move |_, event: &InputEvent, window, cx| {
            if let (InputEvent::PressEnter { .. }, Some(note)) = (event, sent.upgrade()) {
                Note::send(&note, window, cx);
            }
        }).detach();
        note
    });
    let is_heard = on_say.is_some();
    note.update(cx, |note, _| (note.on, note.on_say) = (on, on_say));
    let input = note.read(cx).input.clone();
    crate::chat::ink::hint!(input, ink.say.say(word::CANVAS_NOTE), window, cx);
    let tell = Button::new(SharedString::from(format!("{id}, tell"))).label(ink.say.say(word::CANVAS_TELL)).small().ghost().disabled(!is_heard).on_click(move |_, window, cx| Note::send(&note, window, cx));
    h_flex().w_full().gap(ink.gap[0]).child(div().flex_1().min_w_0().child(Input::new(&input).small())).child(tell).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_family = "wasm")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn a_drawing_is_made_to_fit_its_box_whatever_size_it_says() {
        for tag in ["<svg viewBox='0 0 400 400'>", "<svg width='400' height='400' viewBox='0 0 400 400'>", "<svg width=\"400px\" height=\"400\">"] {
            let made = fitted(&format!("{tag}<rect stroke-width='2'/></svg>"), (180., 64.));
            let (tag, rest) = made.split_once('>').unwrap();
            let of = |name: &str| said(tag, name).unwrap().1.to_string();
            assert_eq!((of("width"), of("height"), of("viewBox"), rest), ("64".into(), "64".into(), "0 0 400 400".into(), "<rect stroke-width='2'/></svg>"));
        }
    }

    #[test]
    fn a_drawing_reaches_nothing_outside_itself() {
        let of = |inside: &str| check_drawing(&format!("<svg viewBox='0 0 9 9'>{inside}</svg>"));
        assert_eq!(of("<defs><linearGradient id='g'/></defs><rect width='9' height='9' fill='url(#g)'/>"), Ok(()));
        for inside in ["<script>x</script>", "<foreignObject/>", "<image href='/etc/hosts'/>", "<use href='https://a.b/c.svg#d'/>", "<rect fill='url(https://a.b/c)'/>", "<a href='#x'><rect/></a>", "<style>@import 'x'</style>"] {
            assert!(of(inside).is_err(), "{inside}");
        }
        assert!(check_drawing("a circle").unwrap_err().contains("nothing round it"));
        assert!(of("<rect").is_err());
        assert!(check_drawing("<svg><rect/></svg>").unwrap_err().contains("says no size"));
    }

    /// A drawing is drawn to know whether it can be: not again at each letter typed beside it.
    #[cfg(not(target_family = "wasm"))]
    #[gpui::test]
    fn a_part_is_checked_once_for_each_text(cx: &mut gpui::TestAppContext) {
        let mut kept = Typed::default();
        let mut part = Part { name: "x".into(), kind: "drawing".into(), text: "<svg viewBox='0 0 9 9'><rect/></svg>".into(), ..Part::default() };
        let mut checked = |part: &Part, cx: &mut gpui::TestAppContext| {
            let said = cx.update(|cx| checked("x", part, &mut kept, cx));
            (said, kept.find::<Result<(), String>>("x, its check").unwrap().entity_id())
        };
        let (first, again) = (checked(&part, cx), checked(&part, cx));
        assert_eq!((&first.0, &first), (&Ok(()), &again));
        part.text = "a circle".into();
        let other = checked(&part, cx);
        assert!(other.0.is_err() && other.1 != first.1);
    }

    #[test]
    fn a_drawing_that_comes_to_thousands_of_shapes_is_told_so_at_once() {
        let groups: String = (1..=16).map(|level| format!("<g id='g{level}'><use href='#g{0}'/><use href='#g{0}'/></g>", level - 1)).collect();
        let bomb = format!("<svg viewBox='0 0 9 9'><defs><g id='g0'><rect width='1' height='1'/></g>{groups}</defs><use href='#g16'/></svg>");
        assert!(check_drawing(&bomb).unwrap_err().contains("more than 3000 shapes"));
    }

    #[test]
    fn a_drawing_is_as_wide_as_a_mockup_unless_it_says_a_width() {
        assert_eq!(as_wide("<svg viewBox='0 0 160 60'><g/></svg>", 480.), "<svg width='480' height='180' viewBox='0 0 160 60'><g/></svg>");
        for said in ["<svg width='20' viewBox='0 0 160 60'></svg>", "<svg></svg>", "<svg viewBox='0 0 0 0'></svg>"] {
            assert_eq!(as_wide(said, 480.), said);
        }
    }

    #[test]
    fn a_picture_is_carried_or_in_the_folder_and_never_fetched() {
        assert!(check_picture("data:image/png;base64,iVBORw0KGgo=").is_ok() && check_picture("shots/home.png").is_ok());
        assert!(check_picture("https://a.b/c.png").unwrap_err().contains("not opened here"));
    }

    #[test]
    fn each_kind_checks_its_own_text_and_an_unknown_one_is_told_which_there_are() {
        assert_eq!(Drawn.check("chart", "x").unwrap_err(), "chart: no such kind of part (there are: mockup, flow, objects, story, drawing, picture)");
        assert_eq!(Drawn.step("objects", "Day", "1").unwrap_err(), "only a flow and a mockup have steps");
        assert_eq!(Drawn.step("flow", "a -> b", "1").unwrap(), "1");
    }
}
