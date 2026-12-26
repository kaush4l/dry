//! The element `workspace`, drawn: every pane at the box `boxes.rs` gives
//! it, its strip of tabs, what its shown tab shows, the dividers between
//! panes and the pointer's drag of one. The same code draws in the Mac's
//! window and on a browser's page.
//!
//! What is Markdown and what is drawn here:
//!
//! | part | where it is said |
//! |---|---|
//! | one tab: its mark, its name, its close button, what a press calls | `ui/components/pane-tab.md` |
//! | one mark of the row that switches panes in a narrow window | `ui/components/pane-mark.md` |
//! | what an empty pane says | `ui/components/pane-empty.md`; the kinds it offers to start, `session-kind.md` |
//! | an instance's run, its question and its box | the instance page's own: `turn-line.md`, `question-card.md`, `instance-panel.md` |
//! | an artifact's text | `artifact-card.md` |
//! | a page in a pane | that page's own file |
//! | where the panes go, their edges, the strip's ground, the dividers, the drag, which pane has the keyboard | here |
//!
//! ```text
//!   reload ──► Drawn::of(the layout, the records) ──► CurrentWorkspace
//!   a frame ──► the element's box is known ──► boxes::laid_out ──► each pane, laid out in its own box
//!                 (side by side, or the focused one alone under the marks)
//!   a divider dragged ──► the layout as it would be, drawn at once ──► let go: resize_pane { divider, by }
//! ```
//!
//! The panes are laid out once the element's own box is known (in the
//! canvas's first step), so they are placed from this frame's size, not
//! the last one's: a window resized shows the panes at their new boxes
//! in the same frame, and `dry --check` measures what a person would see.
//!
//! A terminal in a pane is the element `terminal` itself, as high as the
//! pane: it tells its program the letters that fit its own box when it
//! is painted (`terminal/paint.rs`). One in a tab that does not show is
//! not drawn, so it keeps the size it had.

use std::rc::Rc;

use dry_core::ui::{Call, Data, Element, Given, Node, Ui, word};
use dry_core::{Record, Region, id as token};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, AvailableSpace, Bounds, Context, Div, DragMoveEvent, Entity, Global, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div, point, px, relative, size,
};
use gpui_component::{InteractiveElementExt as _, h_flex, v_flex};

use super::boxes::{self, DividerBox, Measure, PaneBox, Rect, Seen};
use super::shown::{self, Held as Records, Read};
use super::{Kind, Layout, Pane, Thing, Way, moves};
use crate::bridge::{CurrentLook, hsla};
use crate::components::Typed;
use crate::panes::{Touch, fingers};
use crate::view::Probe;

/// The narrowest a tab is squeezed to before the strip scrolls, and the
/// widest one is, in px: a mark and a few letters; a name of a few words.
const LEAST_TAB: f32 = 72.;
const MOST_TAB: f32 = 220.;

/// The widest a mark of the row that switches panes is, in px.
const MOST_MARK: f32 = 140.;

/// How near its end a pane's run counts as at it, in px: less than a line.
const AT_THE_END: f32 = 8.;

/// How wide the line a divider shows under the pointer is, in px.
const DIVIDER_LINE: f32 = 3.;

/// The id of the terminal element a pane shows the session `session` in.
/// One for each session, whichever pane it is in: moved to another pane,
/// it is the same element, scrolled where it was.
pub fn terminal_id(session: &str) -> String {
    format!("panes/terminal/{session}")
}

/// What one pane shows under its strip.
#[derive(Clone, Debug, PartialEq)]
enum Content {
    /// Nothing is open: what the pane says, and the kinds it offers to start.
    Empty { says: Vec<Node>, starts: Vec<Node> },
    /// A session's terminal, by the session's id.
    Terminal(String),
    /// An instance: its run (and its question, when it waits for a yes
    /// or no) scrolling in the room on top, kept at its end while the
    /// person leaves it there, as on its own page; and under it its
    /// panel, with the box that tells it more, in at most `MOST_FOOT` of
    /// the pane, kept at its end too, so the box and its buttons show
    /// however low the pane is. `key` names the two scrolls.
    Run { key: String, run: Vec<Node>, foot: Vec<Node> },
    /// Elements, one under the next, scrolling: an artifact, a page.
    Nodes { key: String, nodes: Vec<Node> },
}

/// The most of a pane's height an instance's panel takes under its run.
const MOST_FOOT: f32 = 0.6;

/// One pane, ready to draw: each tab's elements, and its content.
#[derive(Clone, Debug, PartialEq)]
struct PaneDrawn {
    tabs: Vec<Vec<Node>>,
    content: Content,
}

/// The workspace, ready to draw: made again whenever state is read.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub layout: Layout,
    panes: Vec<PaneDrawn>,
    /// The row that switches panes, a mark each.
    marks: Vec<Node>,
    /// The records each shown instance and artifact is drawn from, kept
    /// so a run that grows between two reloads is filled again (`grew`).
    held: Vec<(Thing, Records)>,
}

/// The workspace every `workspace` element shows, as the last reload read it.
pub struct CurrentWorkspace(pub Rc<Drawn>);

impl Global for CurrentWorkspace {}

/// What a pane shows of the instance `thing`, from its records: its run
/// a line each, what it keeps in front of itself (its plan), the picture it
/// drew last, and its question when it has one; and its panel. The run is
/// kept at its end, so what is new stands there.
fn run_of(ui: &Ui, scratch: &mut Data, thing: &Thing, records: &[(&'static str, Vec<Record>)]) -> Content {
    for (object, held) in records {
        scratch.replace(object, held.clone());
    }
    let under = format!("panes/{}", thing.written());
    let mut run = ui.listed(&format!("{under}/turns"), "turn-line", "turns", scratch);
    run.extend(ui.listed(&format!("{under}/artifacts"), "artifact-card", "artifacts", scratch));
    run.extend(ui.listed(&format!("{under}/picture"), "newest-picture-card", "newest-picture", scratch));
    run.extend(ui.listed(&format!("{under}/question"), "question-card", "question", scratch));
    Content::Run { key: thing.written(), run, foot: ui.listed(&format!("{under}/panel"), "instance-panel", "instance", scratch) }
}

impl Drawn {
    /// The workspace as `read` has it, with the records of `data` in its
    /// components: the tabs (`pane-tabs`), the marks (`panes`), what an
    /// empty pane says (`pane-empty`) and offers (`session-kinds`), and a
    /// page shown in a pane, filled as that page is.
    pub fn of(ui: &Ui, data: &Data, read: &Read) -> Drawn {
        // The components are filled from records of their own object: a
        // pane's from a copy that holds only that pane's.
        let mut scratch = Data::new(ui, |_| Vec::new());
        let all_tabs = data.records("pane-tabs");
        let pane = |(index, pane): (usize, &Pane)| {
            let number = (index + 1).to_string();
            let own: Vec<Record> = all_tabs.iter().filter(|tab| *tab.words("pane") == *number).cloned().collect();
            scratch.replace("pane-tabs", own.clone());
            let under = format!("panes/{number}/tabs");
            let nodes = ui.listed(&under, "pane-tab", "pane-tabs", &scratch);
            // (An element's id says the record it was made from.)
            let tabs = own.iter().map(|tab| nodes.iter().filter(|node| node.id.starts_with(&format!("{under}/1/{}/", tab.id))).cloned().collect()).collect();
            let content = match pane.showing() {
                None => Content::Empty {
                    says: ui.listed(&format!("panes/{number}/empty"), "pane-empty", "pane-empty", data),
                    starts: ui.listed(&format!("panes/{number}/starts"), "session-kind", "session-kinds", data),
                },
                Some(thing) => match thing.kind {
                    Kind::Session => Content::Terminal(thing.id.clone()),
                    Kind::Instance => run_of(ui, &mut scratch, thing, read.of(thing)),
                    Kind::Artifact => {
                        read.of(thing).iter().for_each(|(object, held)| scratch.replace(object, held.clone()));
                        Content::Nodes { key: thing.written(), nodes: ui.listed(&format!("panes/{}", thing.written()), "artifact-card", "artifacts", &scratch) }
                    }
                    // A page as it is drawn folded: its content, then its right column.
                    Kind::Page => {
                        let filled = ui.page(&thing.id).map(|page| page.fill(data).nodes).unwrap_or_default();
                        let in_region = |region: Region| filled.iter().filter(move |node| node.region == region).cloned();
                        Content::Nodes { key: thing.written(), nodes: in_region(Region::Content).chain(in_region(Region::Right)).collect() }
                    }
                },
            };
            PaneDrawn { tabs, content }
        };
        let panes = read.layout.panes().into_iter().enumerate().map(pane).collect();
        Drawn { layout: read.layout.clone(), panes, marks: ui.listed("panes/marks", "pane-mark", "panes", data), held: read.held.clone() }
    }

    /// The ids of the sessions whose terminal a pane shows now, by pane (from 0).
    // (`cfg_attr(..., allow(dead_code))`: `dry --check` and its tests ask;
    // a browser page has neither.)
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub fn terminals(&self) -> Vec<(usize, &str)> {
        let mut shown = Vec::new();
        for (pane, one) in self.panes.iter().enumerate() {
            if let Content::Terminal(session) = &one.content {
                shown.push((pane, session.as_str()));
            }
        }
        shown
    }
}

/// The run of the instance `id` grew between two reloads, or it drew
/// something (`follow.rs`): when a pane shows it, its records of `object`
/// are these from now, and the window is drawn again. The rest of the
/// workspace stays as the reload read it.
pub fn grew(cx: &mut App, id: &str, object: &str, now: &[Record]) {
    let thing = Thing::new(Kind::Instance, id);
    let Some(current) = cx.try_global::<CurrentWorkspace>().map(|current| current.0.clone()) else { return };
    let Some(at) = current.layout.panes().iter().position(|pane| pane.showing() == Some(&thing)) else { return };
    let Some(ui) = cx.try_global::<crate::view::CurrentUi>().map(|current| current.ui.clone()) else { return };
    let mut drawn = (*current).clone();
    let Some((_, records)) = drawn.held.iter_mut().find(|(held, _)| *held == thing) else { return };
    if let Some((_, held)) = records.iter_mut().find(|(of, _)| *of == object) {
        *held = now.to_vec();
    }
    drawn.panes[at].content = run_of(&ui, &mut Data::new(&ui, |_| Vec::new()), &thing, records);
    if drawn != *current {
        cx.set_global(CurrentWorkspace(Rc::new(drawn)));
        cx.refresh_windows();
    }
}

/// An element that does nothing when pressed: as it is, without its call.
/// For the gallery's sample, which has nothing behind it to act on.
fn inert(mut node: Node) -> Node {
    match &mut node.element {
        Element::Button { call, .. } | Element::ActionLine { call, .. } | Element::StatusLine { call, .. } => *call = None,
        _ => {}
    }
    node
}

/// A fixed workspace with nothing behind it, for the gallery: a sample
/// terminal beside an empty pane, a second tab behind the first. Its
/// tabs and buttons are drawn as the real ones are, and do nothing.
fn sample(ui: &Ui, keys: &[dry_core::ui::keys::InForce], language: &dry_core::ui::Language) -> Drawn {
    let record = |id: &str, values: &[(&str, &str)]| Record { id: id.to_string(), values: values.iter().map(|(name, words)| (name.to_string(), words.to_string())).collect() };
    let thing = |written: &str| Thing::read(written).expect("a sample tab is written right");
    let layout = Layout {
        root: super::Node::Split(super::Split {
            way: Way::Row,
            parts: vec![(0.6, super::Node::Pane(Pane::of(vec![thing("session:sample-pane"), thing("instance:sample-helper")]))), (0.4, super::Node::Pane(Pane::default()))],
        }),
        focus: 0,
    };
    let running = [record("sample-pane", &[("name", "shell 1"), ("state", "working")]), record("sample-helper", &[("name", "helper 1"), ("state", "needs-you")])];
    let mut data = Data::new(ui, |_| Vec::new());
    data.replace("pane-tabs", shown::tabs(&layout, &running, ui));
    data.replace("panes", shown::panes(&layout, &running, ui));
    data.replace("pane-empty", shown::empty(keys, crate::keys::on_a_mac(), language));
    data.replace("session-kinds", vec![record("shell", &[("name", "shell"), ("kind", "shell"), ("mode", "native"), ("about", "A shell."), ("runs", "your login shell")])]);
    let mut drawn = Drawn::of(ui, &data, &Read { layout, held: Vec::new() });
    for pane in drawn.panes.iter_mut() {
        pane.tabs = std::mem::take(&mut pane.tabs).into_iter().map(|tab| tab.into_iter().map(inert).collect()).collect();
        if let Content::Empty { starts, .. } = &mut pane.content {
            *starts = std::mem::take(starts).into_iter().map(inert).collect();
        }
    }
    drawn.marks = std::mem::take(&mut drawn.marks).into_iter().map(inert).collect();
    drawn
}

/// What the element keeps from one frame to the next, by its id.
#[derive(Default)]
struct Kept {
    /// A divider being dragged: its number, and by how many hundredths of
    /// its split it has been moved so far.
    dragged: Option<(usize, f32)>,
    /// It is a finger that drags it.
    is_touched: bool,
    /// A drag let go, until the state is read again (which the tool it
    /// was sent to does): what was drawn when it was let go, and the
    /// move. Drawn meanwhile as it was let go, so the divider does not
    /// jump back for a frame.
    sent: Option<(Rc<Drawn>, usize, f32)>,
    /// The pane that had the focus, and what it showed, when the keyboard
    /// was last given to its terminal.
    front: Option<(usize, Option<Thing>)>,
    /// The gallery's sample, made once.
    sample: Option<Rc<Drawn>>,
}

/// A divider being dragged: what the drag carries. Also what shows under
/// the pointer meanwhile: nothing, the divider itself moves.
#[derive(Clone)]
struct Drag {
    number: usize,
    way: Way,
    /// Where its middle was along its split's way when the drag began, in
    /// px from the room's corner, and the room its split's parts share.
    at: f32,
    shared: f32,
}

impl Render for Drag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Set while a pane's content is being drawn: a page shown in a pane
/// that holds the element `workspace` does not draw the panes again
/// inside themselves.
struct Inside;

impl Global for Inside {}

/// The sizes the boxes are made from, as the theme and the font have them now.
fn measure(window: &Window, cx: &App) -> Measure {
    let look = &cx.global::<CurrentLook>().0;
    let body = look.size(token::FONT_SIZE_BODY);
    let (small, medium) = (look.size(token::SPACE_GAP_SM), look.size(token::SPACE_GAP_MD));
    // A strip is as high as a line of the body text with room round it:
    // what a tab, a quiet button with a name in it, takes.
    let strip = (body * 1.5).ceil() + 4. * small;
    Measure { cell: crate::terminal::cell(window, cx), strip, gap: medium, inset: look.size(token::SPACE_INSET_SM), marks: strip }
}

/// The colours and corners the panes are drawn with, from the theme.
struct Paints {
    edge: gpui::Hsla,
    edge_focused: gpui::Hsla,
    strip: gpui::Hsla,
    strip_focused: gpui::Hsla,
    accent: gpui::Hsla,
    radius: Pixels,
    inset: Pixels,
    gap: Pixels,
    small: Pixels,
}

impl Paints {
    fn of(cx: &App) -> Paints {
        let look = &cx.global::<CurrentLook>().0;
        Paints {
            edge: hsla(look.color(token::COLOR_BORDER)),
            edge_focused: hsla(look.color(token::COLOR_ACCENT)),
            strip: hsla(look.color(token::COLOR_BACKGROUND_MUTED)),
            strip_focused: hsla(look.color(token::COLOR_ACCENT_MUTED)),
            accent: hsla(look.color(token::COLOR_ACCENT)),
            radius: px(look.size(token::RADIUS_SM)),
            inset: px(look.size(token::SPACE_INSET_SM)),
            gap: px(look.size(token::SPACE_GAP_MD)),
            small: px(look.size(token::SPACE_GAP_SM)),
        }
    }
}

/// The call that gives the pane numbered `number` the focus.
fn focus_call(number: usize) -> Call {
    Call { tool: "focus_pane".into(), with: [("to".into(), Given::Words(number.to_string().into()))].into() }
}

/// The element with the id `id`. `sample`: it shows the gallery's fixed
/// workspace instead of the kept one. It takes the height its column
/// gives it, and is never lower than a terminal that fills is.
pub fn draw(id: &str, sample_asked: bool, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    if cx.has_global::<Inside>() {
        return div().child(crate::chat::ink::language(cx).say(word::WORKSPACE_NOT_INSIDE)).into_any_element();
    }
    let held: Entity<Kept> = kept.get_or_make(&format!("{id}, what it keeps"), || cx.new(|_| Kept::default()));
    let drawn = match sample_asked {
        true => sample_once(&held, cx),
        false => cx.try_global::<CurrentWorkspace>().map(|current| current.0.clone()),
    };
    let Some(drawn) = drawn else { return div().into_any_element() };
    // A drag that ended: the tool is told where the divider was let go.
    // (The window is drawn again when a drag ends, wherever the pointer was.)
    let (dragged, sent) = held.read_with(cx, |held, _| (held.dragged, held.sent.clone()));
    if sent.as_ref().is_some_and(|(before, _, _)| !Rc::ptr_eq(before, &drawn)) {
        held.update(cx, |held, _| held.sent = None);
    }
    if let Some((number, by)) = dragged.filter(|_| !cx.has_active_drag() && !held.read(cx).is_touched) {
        // Only a move that moved it is sent: one let go where it began,
        // or past where a pane gets no smaller, changes nothing.
        let moved = moves::resize(&drawn.layout, by, Some(number)).is_ok();
        held.update(cx, |held, _| (held.dragged, held.sent) = (None, moved.then(|| (drawn.clone(), number, by))));
        if moved {
            let call = moves_by(number, by);
            let keeps = kept.clone();
            window.defer(cx, move |window, cx| crate::press(call, &keeps, window, cx));
        }
    }
    let measure = measure(window, cx);
    let (_, down) = crate::view::room(window, cx);
    let least = (crate::terminal::least_height(down.into(), measure.cell.1, measure.inset) + measure.strip + 2. * boxes::LINE).max(boxes::least(&measure).1);
    let folded = cx.try_global::<crate::view::Folded>().is_some_and(|folded| folded.0);
    let (id, keeps) = (id.to_string(), kept.clone());
    let panes = canvas(
        move |bounds, window, cx| {
            let at = At { id: &id, sample: sample_asked, measure, folded, bounds };
            let mut laid = lay_out(&drawn, &held, &at, &mut keeps.clone(), window, cx);
            let room = size(AvailableSpace::Definite(bounds.size.width), AvailableSpace::Definite(bounds.size.height));
            laid.prepaint_as_root(bounds.origin, room, window, cx);
            laid
        },
        |_, mut laid, window, cx| laid.paint(window, cx),
    );
    div().w_full().flex().flex_col().min_h(px(least)).child(panes.w_full().flex_1()).into_any_element()
}

/// The gallery's sample, made the first time it is asked for.
fn sample_once(held: &Entity<Kept>, cx: &mut App) -> Option<Rc<Drawn>> {
    if let Some(made) = held.read(cx).sample.clone() {
        return Some(made);
    }
    let ui = cx.try_global::<crate::view::CurrentUi>()?.ui.clone();
    let keys = cx.try_global::<crate::keys::CurrentKeys>().map(|keys| keys.0.clone()).unwrap_or_else(|| Rc::from([]));
    let made = Rc::new(sample(&ui, &keys, crate::chat::ink::language(cx)));
    held.update(cx, |held, _| held.sample = Some(made.clone()));
    Some(made)
}

/// Where and how one drawing is made: the element's id and box, the
/// sizes, and whether the frame is folded.
struct At<'a> {
    id: &'a str,
    sample: bool,
    measure: Measure,
    folded: bool,
    bounds: Bounds<Pixels>,
}

/// Everything the element shows, in its box: the panes side by side with
/// their dividers, or the focused pane alone under the marks.
fn lay_out(drawn: &Drawn, held: &Entity<Kept>, at: &At, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let (width, height) = (f32::from(at.bounds.size.width), f32::from(at.bounds.size.height));
    let room = Rect { x: 0., y: 0., w: width, h: height };
    // While a divider is dragged, or was just let go, the layout is
    // drawn as that move leaves it.
    let moved = held.read_with(cx, |held, _| held.dragged.or(held.sent.as_ref().map(|(_, number, by)| (*number, *by))));
    let layout = moved.and_then(|(number, by)| moves::resize(&drawn.layout, by, Some(number)).ok()).unwrap_or_else(|| drawn.layout.clone());
    let shown = boxes::laid_out(&layout, room, &at.measure, at.folded);
    if !at.sample {
        boxes::see(Some(Seen { room, measure: at.measure, folded: at.folded }));
        give_the_keyboard(drawn, held, kept, window, cx);
    }
    if cx.has_global::<Probe>() {
        let probe = cx.global_mut::<Probe>();
        for pane in shown.panes() {
            let corner = at.bounds.origin + point(px(pane.whole.x), px(pane.whole.y));
            probe.boxes.push((format!("{}/pane/{} (pane)", at.id, pane.pane + 1), Bounds::new(corner, size(px(pane.whole.w), px(pane.whole.h)))));
        }
    }
    let paints = Paints::of(cx);
    let root = div().relative().w(px(width)).h(px(height));
    // A pane's content may be a page, which may hold this element again.
    cx.set_global(Inside);
    let root = match &shown {
        boxes::Shown::Split { panes, dividers } => {
            let drawn_panes: Vec<AnyElement> = panes.iter().map(|pane| pane_drawn(drawn, pane, &layout, at, &paints, kept, window, cx)).collect();
            // The dividers of the layout as kept say where a drag began.
            let kept_dividers = boxes::side_by_side(&drawn.layout, room, &at.measure).1;
            let handles = dividers.iter().map(|divider| {
                let kept_one = kept_dividers.iter().find(|kept| kept.number == divider.number).filter(|_| !at.sample);
                let band = divider_drawn(divider, kept_one, moved.map(|(number, _)| number), &paints);
                let Some(kept_one) = kept_one else { return band.into_any_element() };
                let (seen, keeps) = (Seen { room, measure: at.measure, folded: at.folded }, kept.clone());
                // As a double click on every other edge: the size it began with.
                let middle = moves::to_the_middle(&drawn.layout, divider.number).map(|by| boxes::held_back(&drawn.layout, by, Some(divider.number), Some(&seen)));
                let number = divider.number;
                band.on_double_click(move |_, window, cx| {
                    if let Some(by) = middle {
                        crate::press(moves_by(number, by), &keeps, window, cx);
                    }
                })
                .child(for_fingers(kept_one, held, &drawn.layout, seen))
                .into_any_element()
            });
            let handles: Vec<AnyElement> = handles.collect();
            root.children(drawn_panes).children(handles)
        }
        boxes::Shown::Alone { pane, marks } => {
            let marks = marks.map(|row| marks_drawn(drawn, row, at, &paints, kept, window, cx));
            let pane = pane_drawn(drawn, pane, &layout, at, &paints, kept, window, cx);
            root.children(marks).child(pane)
        }
    };
    cx.remove_global::<Inside>();
    let (held, kept_layout, seen) = (held.clone(), drawn.layout.clone(), Seen { room, measure: at.measure, folded: at.folded });
    root.on_drag_move(move |moved: &DragMoveEvent<Drag>, window, cx| {
        let drag = moved.drag(cx).clone();
        let pointer = moved.event.position - moved.bounds.origin;
        let along = f32::from(if drag.way == Way::Row { pointer.x } else { pointer.y });
        if drag.shared > 0. {
            // As far as the pointer went, but no further than leaves
            // every pane the room it is drawn in.
            let by = boxes::held_back(&kept_layout, (along - drag.at) / drag.shared * 100., Some(drag.number), Some(&seen));
            held.update(cx, |held, _| held.dragged = Some((drag.number, by)));
            window.refresh();
        }
    })
    .into_any_element()
}

/// When another pane has the focus than when this was last asked, or
/// that pane shows another tab: the keyboard goes to its terminal, if it
/// shows one. So the focus moved by a key or a tool is where typing
/// goes, as a press in a terminal always was. Once this drawing is done:
/// the terminal's element is made in it.
fn give_the_keyboard(drawn: &Drawn, held: &Entity<Kept>, kept: &Typed, window: &mut Window, cx: &mut App) {
    let front = (drawn.layout.focus, drawn.layout.focused().showing().cloned());
    if held.read(cx).front.as_ref() == Some(&front) {
        return;
    }
    held.update(cx, |held, _| held.front = Some(front.clone()));
    if let Some(Thing { kind: Kind::Session, id }) = front.1 {
        let (terminal, kept) = (terminal_id(&id), kept.clone());
        window.defer(cx, move |window, cx| crate::terminal::take_the_keyboard(&terminal, &kept, window, cx));
    }
}

/// While `dry --check` lays the page out (`Probe`), a layer recording its
/// parent's box under `id`; nothing otherwise. The parent is `relative`.
fn probe(id: String, cx: &App) -> Option<impl IntoElement + use<>> {
    cx.has_global::<Probe>().then(|| canvas(move |bounds, _, cx| cx.global_mut::<Probe>().boxes.push((id, bounds)), |_, _, _, _| {}).absolute().inset_0())
}

/// One tab of a strip: its component's elements side by side, the first
/// (its name) taking the room and cut where there is too little.
fn tab_drawn(nodes: &[Node], id: String, kept: &mut Typed, window: &mut Window, cx: &mut App) -> Div {
    let mut drawn: Vec<AnyElement> = nodes.iter().map(|node| crate::elements::held(node, kept, window, cx)).collect();
    let rest = drawn.split_off(drawn.len().min(1));
    h_flex()
        .relative()
        .min_w(px(LEAST_TAB))
        .max_w(px(MOST_TAB))
        .children(drawn.into_iter().map(|name| div().flex_1().min_w_0().child(name)))
        .children(rest.into_iter().map(|after| div().flex_none().child(after)))
        .children(probe(id, cx))
}

/// One pane at its box: its edge, its strip of tabs and its content.
/// The focused pane's edge and strip are in the accent. A press in the
/// content of any other gives that pane the focus.
// (`allow`: one drawing needs all of these, and each is its own thing.)
#[allow(clippy::too_many_arguments)]
fn pane_drawn(drawn: &Drawn, at_box: &PaneBox, layout: &Layout, at: &At, paints: &Paints, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(one) = drawn.panes.get(at_box.pane) else { return div().into_any_element() };
    let number = at_box.pane + 1;
    let focused = at_box.pane == layout.focus;
    let tabs: Vec<Div> = one.tabs.iter().enumerate().map(|(place, tab)| tab_drawn(tab, format!("{}/pane/{number}/tab/{} (tab)", at.id, place + 1), kept, window, cx)).collect();
    let strip = h_flex()
        .id(("strip", number))
        .flex_none()
        .w_full()
        .h(px(at.measure.strip))
        .px(paints.small)
        .gap(paints.small)
        .overflow_x_scroll()
        .bg(if focused { paints.strip_focused } else { paints.strip })
        .children(tabs);
    let content = content_drawn(&one.content, number, paints, kept, window, cx);
    let press = (!focused && !at.sample).then(|| (focus_call(number), kept.clone()));
    let under = div().flex_1().min_h_0().w_full().flex().flex_col().child(content).when_some(press, |under, (call, kept)| under.on_mouse_down(MouseButton::Left, move |_, window, cx| crate::press(call.clone(), &kept, window, cx)));
    div()
        .id(("pane", number))
        .absolute()
        .left(px(at_box.whole.x))
        .top(px(at_box.whole.y))
        .w(px(at_box.whole.w))
        .h(px(at_box.whole.h))
        .flex()
        .flex_col()
        .border_1()
        .border_color(if focused { paints.edge_focused } else { paints.edge })
        .rounded(paints.radius)
        .overflow_hidden()
        .child(strip)
        .child(under)
        .into_any_element()
}

/// What a pane shows under its strip.
fn content_drawn(content: &Content, number: usize, paints: &Paints, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    match content {
        // As high as the pane has left: its own element says the rest.
        Content::Terminal(session) => crate::terminal::draw_in_a_pane(&terminal_id(session), session, kept, cx),
        Content::Empty { says, starts } => {
            let says: Vec<AnyElement> = says.iter().map(|node| crate::elements::draw(node, kept, window, cx)).collect();
            let starts: Vec<AnyElement> = starts.iter().map(|node| crate::elements::held(node, kept, window, cx)).collect();
            let offers = h_flex().flex_wrap().justify_center().gap(paints.gap).children(starts);
            div()
                .id(("empty", number))
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .child(v_flex().w_full().items_center().gap(paints.gap).p(paints.inset).children(says).child(offers))
                .into_any_element()
        }
        Content::Run { key, run, foot } => {
            let run = scrolling(&format!("{key}, its run"), run, true, paints, kept, window, cx).flex_1().min_h_0();
            let foot = scrolling(&format!("{key}, its panel"), foot, true, paints, kept, window, cx).flex_none().max_h(relative(MOST_FOOT)).border_t_1().border_color(paints.edge);
            v_flex().flex_1().min_h_0().w_full().child(run).child(foot).into_any_element()
        }
        Content::Nodes { key, nodes } => scrolling(key, nodes, false, paints, kept, window, cx).flex_1().min_h_0().into_any_element(),
    }
}

/// `nodes` one under the next, in a box that scrolls. How far it is
/// scrolled is kept under `key`, which names what it shows: so a tab
/// moved to another pane is where it was. `at_end`: it is kept at its end
/// while the person leaves it there.
fn scrolling(key: &str, nodes: &[Node], at_end: bool, paints: &Paints, kept: &mut Typed, window: &mut Window, cx: &mut App) -> gpui::Stateful<Div> {
    let scroll = kept.get_or_make(&format!("panes/{key}, its scroll"), || cx.new(|_| ScrollHandle::new())).read(cx).clone();
    // (`offset` goes from 0 at the top down to minus `max_offset` at the end.)
    if at_end && f32::from(scroll.max_offset().y + scroll.offset().y) < AT_THE_END {
        scroll.scroll_to_bottom();
    }
    let drawn: Vec<AnyElement> = nodes.iter().map(|node| crate::elements::draw(node, kept, window, cx)).collect();
    div()
        .id(SharedString::from(format!("pane showing {key}")))
        .w_full()
        .overflow_y_scroll()
        .track_scroll(&scroll)
        .child(v_flex().w_full().min_w_0().gap(paints.gap).p(paints.inset).children(drawn))
}

/// The row of marks that switches panes, where one pane is shown alone.
fn marks_drawn(drawn: &Drawn, row: Rect, at: &At, paints: &Paints, kept: &mut Typed, window: &mut Window, cx: &mut App) -> AnyElement {
    let marks: Vec<AnyElement> = drawn.marks.iter().map(|node| crate::elements::held(node, kept, window, cx)).collect();
    let placed = marks.into_iter().enumerate().map(|(place, mark)| div().relative().flex_none().max_w(px(MOST_MARK)).child(mark).children(probe(format!("{}/mark/{} (mark)", at.id, place + 1), cx)));
    h_flex()
        .id("marks")
        .absolute()
        .left(px(row.x))
        .top(px(row.y))
        .w(px(row.w))
        .h(px(row.h))
        .gap(paints.small)
        .overflow_x_scroll()
        .children(placed.collect::<Vec<_>>())
        .into_any_element()
}

/// One divider, in the gap between two parts: nothing at rest (the gap
/// is what parts the panes), a line in the accent under the pointer and
/// while it is dragged, and the pointer's own sign that it can be moved.
/// `kept`: its box in the layout as kept, where a drag begins.
fn divider_drawn(divider: &DividerBox, kept: Option<&DividerBox>, dragged: Option<usize>, paints: &Paints) -> Stateful<Div> {
    let group = SharedString::from(format!("divider-{}", divider.number));
    let accent = paints.accent;
    let held = dragged == Some(divider.number);
    let line = div().flex_none().rounded_full().when(held, |line| line.bg(accent)).group_hover(group.clone(), move |line| line.bg(accent));
    let band = div().id(("divider", divider.number)).group(group).absolute().left(px(divider.band.x)).top(px(divider.band.y)).w(px(divider.band.w)).h(px(divider.band.h)).flex().items_center().justify_center();
    let band = match divider.way {
        Way::Row => band.cursor_col_resize().child(line.w(px(DIVIDER_LINE)).h_full()),
        Way::Column => band.cursor_row_resize().child(line.h(px(DIVIDER_LINE)).w_full()),
    };
    // The sample's divider shows where the pointer is, and moves nothing.
    let drag = kept.map(|kept| {
        let at = match kept.way {
            Way::Row => kept.band.x + kept.band.w / 2.,
            Way::Column => kept.band.y + kept.band.h / 2.,
        };
        Drag { number: kept.number, way: kept.way, at, shared: kept.shared }
    });
    band.when_some(drag, |band, drag| band.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone())))
}

/// The press that moves a divider: the tool's, by hundredths.
fn moves_by(number: usize, by: f32) -> Call {
    Call { tool: "resize_pane".into(), with: [("divider".into(), Given::Words(number.to_string().into())), ("by".into(), Given::Words(format!("{by:.2}").into()))].into() }
}

/// How near a divider a finger takes hold of it, on either side, in px.
const FINGER: Pixels = px(8.);

/// The same divider under a finger: it is drawn where the finger has it,
/// and kept when that lets go, as the pointer's drag is.
fn for_fingers(divider: &DividerBox, held: &Entity<Kept>, layout: &Layout, seen: Seen) -> impl IntoElement + use<> {
    let (number, way, shared) = (divider.number, divider.way, divider.shared);
    let (held, layout) = (held.clone(), layout.clone());
    fingers(format!("divider {number}").into(), || 0., |band| band.extend(gpui::Edges::all(FINGER)), move |touch, _, cx| {
        let dragged = match touch {
            Touch::Moved { by, .. } if shared > 0. => {
                let along = f32::from(if way == Way::Row { by.x } else { by.y });
                Some((Some((number, boxes::held_back(&layout, along / shared * 100., Some(number), Some(&seen)))), true))
            }
            Touch::Moved { .. } => None,
            Touch::Ended => Some((held.read(cx).dragged, false)),
            Touch::Cancelled => Some((None, false)),
        };
        if let Some(dragged) = dragged {
            held.update(cx, |held, _| (held.dragged, held.is_touched) = dragged);
        }
    })
}

/// What `dry --check` found wrong with the workspace it just drew, from
/// the boxes it recorded (`boxes`), one line each: as many panes as the
/// room holds, each inside the element and clear of the others; each tab
/// inside its pane; what a pane shows inside it across; and each open
/// terminal told the letters that fit its own pane.
#[cfg(not(target_family = "wasm"))]
pub fn out_of_place(boxes: &[(String, Bounds<Pixels>)], drawn: &Drawn) -> Vec<String> {
    let mut problems = Vec::new();
    let Some((_, room)) = boxes.iter().find(|(id, _)| id.starts_with("workspace/") && id.ends_with("(workspace)")) else {
        return vec!["the workspace page did not draw its element".to_string()];
    };
    let Some(seen) = boxes::seen() else { return vec!["the workspace was drawn, and said nothing of its room".to_string()] };
    let expected = boxes::laid_out(&drawn.layout, seen.room, &seen.measure, seen.folded).panes();
    let panes: Vec<(usize, Bounds<Pixels>)> = boxes.iter().filter(|(id, _)| id.starts_with("workspace/") && id.ends_with("(pane)")).filter_map(|(id, bounds)| Some((id.rsplit('/').next()?.split(' ').next()?.parse().ok()?, *bounds))).collect();
    if panes.len() != expected.len() {
        problems.push(format!("{} panes drawn, where {} fit the room", panes.len(), expected.len()));
    }
    let left = |bounds: &Bounds<Pixels>| f32::from(bounds.left());
    let right = |bounds: &Bounds<Pixels>| f32::from(bounds.right());
    let top = |bounds: &Bounds<Pixels>| f32::from(bounds.top());
    let bottom = |bounds: &Bounds<Pixels>| f32::from(bounds.bottom());
    let inside_across = |inner: &Bounds<Pixels>, outer: &Bounds<Pixels>| left(inner) >= left(outer) - 0.5 && right(inner) <= right(outer) + 0.5;
    for (at, (number, one)) in panes.iter().enumerate() {
        if !inside_across(one, room) || top(one) < top(room) - 0.5 || bottom(one) > bottom(room) + 0.5 {
            problems.push(format!("pane {number} leaves the workspace ({one:?} in {room:?})"));
        }
        for (other_number, other) in &panes[at + 1..] {
            let apart = right(one) <= left(other) + 0.5 || right(other) <= left(one) + 0.5 || bottom(one) <= top(other) + 0.5 || bottom(other) <= top(one) + 0.5;
            if !apart {
                problems.push(format!("pane {number} lies over pane {other_number}"));
            }
        }
    }
    // Which pane an element's id says it is drawn in: a tab's and an
    // empty pane's by its number, a run's or an artifact's by its thing.
    let pane_of = |id: &str| -> Option<usize> {
        let numbered = |rest: &str| rest.split('/').next()?.parse::<usize>().ok();
        if let Some(rest) = id.strip_prefix("workspace/").and_then(|rest| rest.split_once("/pane/")).map(|(_, rest)| rest) {
            return numbered(rest);
        }
        let rest = id.strip_prefix("panes/")?;
        numbered(rest).or_else(|| drawn.layout.things().into_iter().find(|thing| rest.starts_with(&format!("{}/", thing.written()))).and_then(|thing| drawn.layout.find(thing)).map(|(pane, _)| pane + 1))
    };
    for (id, bounds) in boxes.iter().filter(|(id, _)| !id.ends_with("(pane)")) {
        let Some(number) = pane_of(id) else { continue };
        let Some((_, pane)) = panes.iter().find(|(drawn, _)| *drawn == number) else { continue };
        if !inside_across(bounds, pane) {
            problems.push(format!("{id} leaves pane {number}"));
        }
    }
    // A terminal the check opened was painted in its pane, and wants the
    // letters the pane's box has room for.
    for (pane, session) in drawn.terminals() {
        let (Some(wanted), Some(at)) = (crate::terminals::wanted(session), expected.iter().find(|shown| shown.pane == pane)) else { continue };
        let fits = boxes::terminal(at.content, &seen.measure);
        if wanted != fits {
            problems.push(format!("the terminal of {session} in pane {} wants {wanted:?} letters and lines, and its pane has room for {fits:?}", pane + 1));
        }
    }
    problems.sort();
    problems.dedup();
    problems
}

/// How many of the terminals `drawn` shows were just told the letters
/// that fit their own pane: what `dry --check` counts, so it says how
/// often that was looked at.
#[cfg(not(target_family = "wasm"))]
pub fn told(drawn: &Drawn) -> usize {
    let Some(seen) = boxes::seen() else { return 0 };
    let shown = boxes::laid_out(&drawn.layout, seen.room, &seen.measure, seen.folded).panes();
    let fits = |(pane, session): &(usize, &str)| shown.iter().find(|at| at.pane == *pane).is_some_and(|at| crate::terminals::wanted(session) == Some(boxes::terminal(at.content, &seen.measure)));
    drawn.terminals().iter().filter(|one| fits(one)).count()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;

    /// The sample state `dry --check` draws with, filled as a reload fills it.
    fn drawn(panes: usize) -> Drawn {
        let ui = Ui::shipped();
        let (shown, kept) = crate::running::sample(12);
        let read = shown::sample(panes, &shown, &LANGUAGES[0]);
        let running = crate::running::records(&shown, crate::instances::shown::On::ThisMachine, &kept, Vec::new(), Some("helper-1"), &LANGUAGES[0]);
        let mut data = Data::new(ui, |_| Vec::new());
        data.replace("pane-tabs", shown::tabs(&read.layout, &running, ui));
        data.replace("panes", shown::panes(&read.layout, &running, ui));
        data.replace("pane-empty", shown::empty(&[], true, &LANGUAGES[0]));
        data.replace("session-kinds", crate::sessions::shown::kinds(&LANGUAGES[0]));
        Drawn::of(ui, &data, &read)
    }

    fn calls(nodes: &[Node]) -> Vec<String> {
        nodes
            .iter()
            .filter_map(|node| match &node.element {
                Element::Button { call: Some(call), .. } | Element::ActionLine { call: Some(call), .. } | Element::StatusLine { call: Some(call), .. } => Some(format!("{} {:?}", call.tool, call.with.iter().map(|(name, given)| format!("{name}: {given:?}")).collect::<Vec<_>>())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn each_pane_has_its_own_tabs_each_a_name_that_shows_it_and_a_button_that_closes_it() {
        let drawn = drawn(4);
        assert_eq!(drawn.panes.iter().map(|pane| pane.tabs.len()).collect::<Vec<_>>(), [1, 2, 2, 0]);
        let second = &drawn.panes[1].tabs[1];
        assert_eq!(calls(second), [r#"show_tab ["to: Words(\"page:settings/keys\")"]"#, r#"close_tab ["tab: Words(\"page:settings/keys\")"]"#]);
        // The shown tab is marked as picked; the other of its pane is not.
        let picked = |tab: &[Node]| matches!(&tab[0].element, Element::ActionLine { picked: Some(_), .. });
        assert!(picked(&drawn.panes[1].tabs[0]) && !picked(second));
        // A tab of something that runs has its mark; a page has none.
        assert!(matches!(&drawn.panes[0].tabs[0][0].element, Element::ActionLine { name, state: Some(state), .. } if &**name == "shell 1" && &**state == "working"));
        assert!(matches!(&second[0].element, Element::ActionLine { state: None, .. }));
        // No element of one pane has the id of another's.
        let ids: Vec<&str> = drawn.panes.iter().flat_map(|pane| pane.tabs.iter().flatten()).map(|node| &*node.id).collect();
        assert!(ids.iter().enumerate().all(|(at, id)| !ids[..at].contains(id)), "{ids:?}");
    }

    #[test]
    fn a_pane_shows_a_terminal_a_run_an_artifact_or_what_an_empty_one_says() {
        let drawn = drawn(4);
        assert_eq!(drawn.terminals(), [(0, "shell-1")]);
        assert_eq!(terminal_id("shell-1"), "panes/terminal/shell-1");
        // An artifact: its one card.
        let Content::Nodes { nodes, .. } = &drawn.panes[1].content else { panic!("{:?}", drawn.panes[1].content) };
        assert!(matches!(nodes.as_slice(), [Node { element: Element::Card { .. }, .. }]), "{nodes:?}");
        // An instance: its run a line each and its question; under them its panel.
        let Content::Run { key, run, foot } = &drawn.panes[2].content else { panic!("{:?}", drawn.panes[2].content) };
        assert_eq!((key.as_str(), run.len(), foot.len()), ("instance:helper-1", 7, 1));
        assert!(run.iter().chain(foot).all(|node| node.id.starts_with("panes/instance:helper-1/")));
        assert!(run.last().is_some_and(|node| node.id.starts_with("panes/instance:helper-1/question/")), "{:?}", run.last());
        // Its plan and the picture it drew last stand before that, each as on its own page.
        for what in ["artifacts", "picture"] {
            assert!(run.iter().any(|node| node.id.starts_with(&format!("panes/instance:helper-1/{what}/"))), "{what}");
        }
        // An empty pane: its words, and a button for each kind to start.
        let Content::Empty { says, starts } = &drawn.panes[3].content else { panic!("{:?}", drawn.panes[3].content) };
        assert!(matches!(&says[0].element, Element::Empty { title, .. } if &**title == "Nothing is open here"));
        assert_eq!(starts.len(), crate::sessions::shown::kinds(&LANGUAGES[0]).len());
        assert!(calls(starts).iter().all(|call| call.starts_with("start_session")));
    }

    #[test]
    fn a_page_in_a_pane_is_its_content_and_then_its_right_column() {
        let ui = Ui::shipped();
        let layout = Layout { root: super::super::Node::Pane(Pane::of(vec![Thing::new(Kind::Page, "server")])), focus: 0 };
        let data = Data::new(ui, |_| Vec::new());
        let drawn = Drawn::of(ui, &data, &Read { layout, held: Vec::new() });
        let Content::Nodes { nodes, .. } = &drawn.panes[0].content else { panic!("{:?}", drawn.panes[0].content) };
        let regions: Vec<Region> = nodes.iter().map(|node| node.region).collect();
        assert!(regions.contains(&Region::Content) && regions.contains(&Region::Right));
        assert!(regions.iter().position(|region| *region == Region::Right) > regions.iter().rposition(|region| *region == Region::Content));
    }

    #[test]
    fn there_is_a_mark_for_each_pane_that_gives_it_the_focus() {
        let drawn = drawn(4);
        assert_eq!(calls(&drawn.marks), (1..=4).map(|number| format!(r#"focus_pane ["to: Words(\"{number}\")"]"#)).collect::<Vec<_>>());
        assert!(matches!(&drawn.marks[0].element, Element::StatusLine { name, open: Some(_), .. } if &**name == "Pane 1"));
        assert!(matches!(&drawn.marks[1].element, Element::StatusLine { open: None, .. }));
    }

    #[test]
    fn the_gallerys_sample_is_drawn_as_a_real_one_and_does_nothing_when_pressed() {
        let sample = sample(Ui::shipped(), &[], &LANGUAGES[0]);
        assert_eq!(super::super::said(&sample.layout), "row(60 *[session:sample-pane] instance:sample-helper | 40 -)");
        assert_eq!(sample.terminals(), [(0, "sample-pane")]);
        let all: Vec<Node> = sample.panes.iter().flat_map(|pane| pane.tabs.iter().flatten().cloned()).chain(sample.marks.clone()).collect();
        assert!(all.len() >= 6 && calls(&all).is_empty(), "{:?}", calls(&all));
        let Content::Empty { starts, .. } = &sample.panes[1].content else { panic!() };
        assert!(!starts.is_empty() && calls(starts).is_empty());
    }
}
